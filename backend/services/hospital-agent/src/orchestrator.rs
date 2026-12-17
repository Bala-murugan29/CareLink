use crate::a2a_client::{send_to_insurer, PartnerTarget};
use crate::repo::*;
use crate::state::AppState;
use carelink_core::{append_audit_pool, match_escalation_rule, AuditWrite};
use carelink_proto::MessageType;
use carelink_types::*;
use chrono::{NaiveDate, Utc};
use serde_json::json;
use std::str::FromStr;
use uuid::Uuid;

/// Dispatches an asynchronous signed `ELIGIBILITY_REQUEST` to the configured insurer agent,
/// stores the result, caches a short-lived snapshot in Redis, evaluates escalation rules,
/// pushes to the HIS adapter, and streams the live update over WebSocket.
pub async fn run_eligibility_flow(
    state: AppState,
    tenant_id: Uuid,
    case_id: Uuid,
    consent_ref: Uuid,
    trace_id: String,
    idempotency_key: String,
) {
    let Ok(case_row) = fetch_case_row(&state.db, tenant_id, case_id).await else {
        return;
    };
    let Ok(partner) = resolve_partner(&state.db, &case_row.insurer_id.to_string()).await else {
        return;
    };

    let policy_number = state
        .cipher
        .decrypt_str(&case_row.policy_number_enc, "case:policy_number")
        .unwrap_or_default();
    let member_id = case_row
        .member_id_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "case:member_id").ok());
    let patient_name = state
        .cipher
        .decrypt_str(&case_row.full_name_enc, "patient:full_name")
        .unwrap_or_default();
    let dob_str = state
        .cipher
        .decrypt_str(&case_row.dob_enc, "patient:dob")
        .unwrap_or_else(|_| "1990-01-01".to_string());
    let date_of_birth = NaiveDate::parse_from_str(&dob_str, "%Y-%m-%d")
        .unwrap_or_else(|_| Utc::now().date_naive());
    let phone_last4 = case_row
        .phone_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "patient:phone").ok())
        .map(|p| {
            let digits: Vec<char> = p.chars().filter(|c| c.is_ascii_digit()).collect();
            digits.iter().rev().take(4).copied().collect::<String>().chars().rev().collect()
        });
    let national_health_id = case_row
        .national_health_id_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "patient:nhid").ok());
    let diagnosis_codes = case_row
        .diagnosis_codes_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "case:diagnosis").ok())
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default();

    let urgency = Urgency::from_str(&case_row.urgency).unwrap_or(Urgency::Planned);
    let service_category =
        ServiceCategory::from_str(&case_row.service_category).unwrap_or(ServiceCategory::Inpatient);

    let req_payload = A2aEligibilityRequest {
        case_id: case_id.to_string(),
        hospital_id: state.config.agent_id.clone(),
        urgency,
        policy_number: Some(policy_number.clone()),
        member_id,
        national_health_id,
        patient_name,
        date_of_birth,
        phone_last4,
        admission_datetime: case_row.admission_at,
        service_category,
        diagnosis_codes,
    };

    let prev_state = CaseState::from_str(&case_row.state).unwrap_or(CaseState::Created);
    let ttl_ms = if urgency == Urgency::Emergency {
        15_000
    } else {
        10_000
    };

    insert_case_event(
        &state.db,
        case_id,
        Some(prev_state),
        CaseState::EligibilitySent,
        ActorType::Agent,
        Some(&state.config.agent_id),
        Some("OUT"),
        Some("ELIGIBILITY_REQUEST"),
        Some("SENT"),
        "Eligibility request dispatched to insurer agent.",
        json!({ "partner_id": partner.agent_id }),
    )
    .await;

    match send_to_insurer(
        &state,
        &partner,
        case_id,
        &idempotency_key,
        MessageType::EligibilityRequest,
        &consent_ref.to_string(),
        &trace_id,
        ttl_ms,
        &req_payload,
    )
    .await
    {
        Ok((resp_env, latency_ms)) => {
            if let Ok(mut result) = serde_json::from_slice::<EligibilityResult>(&resp_env.payload) {
                result.received_at = Some(Utc::now());
                result.latency_ms = Some(latency_ms);
                apply_eligibility_result(
                    &state,
                    tenant_id,
                    case_id,
                    &partner,
                    &policy_number,
                    urgency,
                    result,
                    consent_ref,
                )
                .await;
            } else {
                handle_insurer_unreachable(&state, case_id, &partner, "Invalid response payload.")
                    .await;
            }
        }
        Err(err) => {
            tracing::warn!(case_id = %case_id, code = err.code.as_str(), "eligibility A2A call failed");
            handle_insurer_unreachable(&state, case_id, &partner, &err.public_message).await;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn apply_eligibility_result(
    state: &AppState,
    tenant_id: Uuid,
    case_id: Uuid,
    partner: &PartnerTarget,
    policy_number: &str,
    urgency: Urgency,
    result: EligibilityResult,
    consent_ref: Uuid,
) {
    let check_id = Uuid::now_v7();
    let _ = sqlx::query(
        r#"
        INSERT INTO eligibility_checks (
            id, case_id, status, premium_status, plan_name,
            policy_valid_from, policy_valid_to, premium_paid_until,
            sum_insured_minor, balance_sum_insured_minor, room_rent_limit_minor,
            copay_percent, waiting_period_flags, network_hospital, cashless_allowed,
            identity_match_score, reason_codes, valid_until, received_at, latency_ms
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16::numeric,$17,$18,now(),$19)
        "#,
    )
    .bind(check_id)
    .bind(case_id)
    .bind(result.status.as_str())
    .bind(result.premium_status.as_str())
    .bind(&result.plan_name)
    .bind(result.policy_valid_from)
    .bind(result.policy_valid_to)
    .bind(result.premium_paid_until)
    .bind(result.sum_insured_minor)
    .bind(result.balance_sum_insured_minor)
    .bind(result.room_rent_limit_minor)
    .bind(result.copay_percent.map(|c| c as i32))
    .bind(result.waiting_period_flags.clone().unwrap_or_default())
    .bind(result.network_hospital)
    .bind(result.cashless_allowed)
    .bind(result.identity_match_score)
    .bind(&result.reason_codes)
    .bind(result.valid_until)
    .bind(result.latency_ms)
    .execute(&state.db)
    .await;

    let (next_state, outcome) = match result.status {
        EligibilityStatus::Active => (CaseState::EligibilityReceived, Some(CaseOutcome::Eligible)),
        EligibilityStatus::GracePeriod => {
            (CaseState::EligibilityReceived, Some(CaseOutcome::Partial))
        }
        EligibilityStatus::Lapsed | EligibilityStatus::Inactive | EligibilityStatus::NotFound => (
            CaseState::EligibilityReceived,
            Some(CaseOutcome::NotEligible),
        ),
        EligibilityStatus::IdentityMismatch
        | EligibilityStatus::NeedsReview
        | EligibilityStatus::PendingApproval => {
            (CaseState::Escalated, Some(CaseOutcome::Unresolved))
        }
    };

    let _ = sqlx::query(
        r#"
        UPDATE verification_cases
        SET state = $2,
            outcome = COALESCE($3, outcome),
            insurer_unreachable = false,
            version = version + 1,
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(case_id)
    .bind(next_state.as_str())
    .bind(outcome.map(|o| o.as_str()))
    .execute(&state.db)
    .await;

    // Cache short-lived snapshot for graceful degradation if the insurer goes offline later.
    let cache_key = snapshot_cache_key(state, &partner.agent_id, policy_number);
    state
        .cache
        .set_json_ex(&cache_key, &result, state.config.cache_ttl_secs)
        .await;

    insert_case_event(
        &state.db,
        case_id,
        Some(CaseState::EligibilitySent),
        next_state,
        ActorType::InsurerAgent,
        Some(&partner.agent_id),
        Some("IN"),
        Some("ELIGIBILITY_RESPONSE"),
        Some(result.status.as_str()),
        &format!(
            "Insurer verified eligibility: {} (premium {}).",
            result.status.as_str(),
            result.premium_status.as_str()
        ),
        json!({
            "status": result.status.as_str(),
            "premium_status": result.premium_status.as_str(),
            "latency_ms": result.latency_ms
        }),
    )
    .await;

    let _ = append_audit_pool(
        &state.db,
        AuditWrite {
            actor_type: ActorType::InsurerAgent,
            actor_id: &partner.agent_id,
            action: "ELIGIBILITY_RETURNED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("INSURANCE_VERIFICATION"),
            consent_id: Some(consent_ref),
            detail: json!({
                "eligibility_ref": check_id,
                "status": result.status.as_str(),
                "reason_codes": result.reason_codes
            }),
        },
    )
    .await;

    // Evaluate configured escalation rules or default exception triggers (PRD §6.4).
    let policy_rules = load_escalation_policy(&state.db).await;
    let facts = json!({
        "urgency": urgency.as_str(),
        "eligibility": {
            "status": result.status.as_str(),
            "premium_status": result.premium_status.as_str(),
        }
    });
    if let Some(action) = match_escalation_rule(&policy_rules, &facts) {
        let _ = create_escalation(
            state,
            case_id,
            result.status.as_str(),
            action.severity,
            &format!("Eligibility requires review: {}", result.status.as_str()),
            vec!["Verified with insurer agent via A2A".into()],
            "Review patient policy details or contact billing executive.",
            action.sla_minutes,
        )
        .await;
    } else if matches!(
        result.status,
        EligibilityStatus::IdentityMismatch
            | EligibilityStatus::NeedsReview
            | EligibilityStatus::GracePeriod
    ) {
        let sev = if urgency == Urgency::Emergency {
            Severity::High
        } else {
            Severity::Medium
        };
        let _ = create_escalation(
            state,
            case_id,
            result.status.as_str(),
            sev,
            &format!(
                "Automated check returned {} (reasons: {}).",
                result.status.as_str(),
                result.reason_codes.join(", ")
            ),
            vec!["Signed eligibility check completed with insurer agent".into()],
            "Confirm details with patient or follow up with insurer desk.",
            if urgency == Urgency::Emergency { 15 } else { 30 },
        )
        .await;
    }

    state
        .events
        .emit_case_event(
            "case.eligibility_received",
            &case_id.to_string(),
            Some(json!({
                "status": result.status.as_str(),
                "premium_status": result.premium_status.as_str(),
                "balance_sum_insured_minor": result.balance_sum_insured_minor
            })),
        )
        .await;

    // Push result asynchronously to configured HIS/FHIR adapter (non-blocking).
    if let Ok(row) = fetch_case_row(&state.db, tenant_id, case_id).await {
        if let Ok(hydrated) = hydrate_case(state, &row, false, false).await {
            if let Err(e) = state.his.push_result(&hydrated).await {
                tracing::debug!(case_id = %case_id, error = %e, "HIS adapter push skipped/failed");
            }
        }
    }
}

async fn handle_insurer_unreachable(
    state: &AppState,
    case_id: Uuid,
    partner: &PartnerTarget,
    detail_msg: &str,
) {
    let _ = sqlx::query(
        r#"
        UPDATE verification_cases
        SET insurer_unreachable = true,
            state = CASE WHEN state = 'CLOSED' THEN 'CLOSED' ELSE 'ESCALATED' END,
            version = version + 1,
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(case_id)
    .execute(&state.db)
    .await;

    insert_case_event(
        &state.db,
        case_id,
        Some(CaseState::EligibilitySent),
        CaseState::Escalated,
        ActorType::Agent,
        Some(&state.config.agent_id),
        Some("OUT"),
        Some("ELIGIBILITY_REQUEST"),
        Some("FAILED"),
        "Insurer agent unreachable after retries; queued to dead-letter stream.",
        json!({ "partner_id": partner.agent_id, "reason": detail_msg }),
    )
    .await;

    let _ = create_escalation(
        state,
        case_id,
        "INSURER_UNREACHABLE",
        Severity::High,
        "Insurer agent could not be reached after bounded retries.",
        vec![
            "Attempted gRPC A2A connection with backoff".into(),
            "Attempted signed HTTP/JSON fallback if configured".into(),
        ],
        "Proceed under emergency protocol if urgent; retry verification once partner recovers.",
        15,
    )
    .await;

    state
        .events
        .emit_case_event(
            "case.insurer_unreachable",
            &case_id.to_string(),
            Some(json!({ "partner_id": partner.agent_id })),
        )
        .await;
}

/// Applies an incoming or synchronous `PreAuthResponse` to `preauth_decisions` and `verification_cases`.
pub async fn persist_preauth_decision(
    state: &AppState,
    case_id: Uuid,
    preauth_request_id: Uuid,
    actor_id: &str,
    resp: &PreAuthResponse,
) -> AppResult<()> {
    let conditions_val = serde_json::to_value(&resp.conditions).unwrap_or_else(|_| json!([]));
    sqlx::query(
        r#"
        INSERT INTO preauth_decisions (
            id, preauth_request_id, external_preauth_id, decision,
            approved_amount_minor, valid_from, valid_to, conditions,
            reason_codes, requested_documents, decision_source,
            reviewer_ref, next_action, received_at
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,now())
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(preauth_request_id)
    .bind(&resp.preauth_id)
    .bind(resp.decision.as_str())
    .bind(resp.approved_amount_minor)
    .bind(resp.valid_from)
    .bind(resp.valid_to)
    .bind(conditions_val)
    .bind(&resp.reason_codes)
    .bind(resp.requested_documents.clone().unwrap_or_default())
    .bind(resp.decision_source.as_str())
    .bind(&resp.reviewer_ref)
    .bind(resp.next_action.as_str())
    .execute(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let req_status = if resp.decision == PreAuthDecisionType::NeedsReview {
        "ESCALATED"
    } else {
        "DECIDED"
    };
    let _ = sqlx::query(
        "UPDATE preauth_requests SET status = $2, updated_at = now() WHERE id = $1",
    )
    .bind(preauth_request_id)
    .bind(req_status)
    .execute(&state.db)
    .await;

    let (next_state, outcome) = match resp.decision {
        PreAuthDecisionType::Approved => (CaseState::PreauthDecided, Some(CaseOutcome::Eligible)),
        PreAuthDecisionType::PartiallyApproved => {
            (CaseState::PreauthDecided, Some(CaseOutcome::Partial))
        }
        PreAuthDecisionType::Rejected => {
            (CaseState::PreauthDecided, Some(CaseOutcome::NotEligible))
        }
        PreAuthDecisionType::NeedsReview => (CaseState::Escalated, Some(CaseOutcome::Unresolved)),
    };

    let _ = sqlx::query(
        r#"
        UPDATE verification_cases
        SET state = CASE WHEN state = 'CLOSED' THEN 'CLOSED' ELSE $2 END,
            outcome = COALESCE($3, outcome),
            version = version + 1,
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(case_id)
    .bind(next_state.as_str())
    .bind(outcome.map(|o| o.as_str()))
    .execute(&state.db)
    .await;

    insert_case_event(
        &state.db,
        case_id,
        Some(CaseState::PreauthSent),
        next_state,
        ActorType::InsurerAgent,
        Some(actor_id),
        Some("IN"),
        Some("PREAUTH_RESPONSE"),
        Some(resp.decision.as_str()),
        &format!("Pre-authorization decision: {}.", resp.decision.as_str()),
        json!({
            "decision": resp.decision.as_str(),
            "approved_amount_minor": resp.approved_amount_minor,
            "decision_source": resp.decision_source.as_str()
        }),
    )
    .await;

    let _ = append_audit_pool(
        &state.db,
        AuditWrite {
            actor_type: ActorType::InsurerAgent,
            actor_id,
            action: "PREAUTH_DECIDED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("PREAUTH"),
            consent_id: None,
            detail: json!({
                "preauth_id": resp.preauth_id,
                "decision": resp.decision.as_str(),
                "approved_amount_minor": resp.approved_amount_minor
            }),
        },
    )
    .await;

    state
        .events
        .emit_case_event(
            "case.preauth_decided",
            &case_id.to_string(),
            Some(json!({
                "decision": resp.decision.as_str(),
                "approved_amount_minor": resp.approved_amount_minor,
                "preauth_id": resp.preauth_id
            })),
        )
        .await;

    Ok(())
}
