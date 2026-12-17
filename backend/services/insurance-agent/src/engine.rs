use crate::state::AppState;
use carelink_core::{
    append_audit_tx, evaluate_preauth_rules, verify_envelope_signature, AdapterError, AuditWrite,
    CoverageContext, PolicyQuery, PolicyRecord, PreAuthEvalContext,
};
use carelink_crypto::{parse_verifying_key, verifying_key_from_slice};
use carelink_proto::Envelope;
use carelink_types::*;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::str::FromStr;
use std::time::Instant;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct HospitalRecord {
    pub id: Uuid,
    pub hospital_code: String,
    pub name: String,
    pub agent_id: String,
    pub agent_endpoint: Option<String>,
    pub http_endpoint: Option<String>,
    pub network_status: String,
    pub cashless_enabled: bool,
    pub allowed_service_categories: Vec<String>,
}

/// Ensures the default hospital's generated Ed25519 public key is registered on startup if provided.
pub async fn ensure_bootstrap_hospital_key(state: &AppState) -> anyhow::Result<()> {
    let Some(pem) = state
        .config
        .default_hospital_public_key_pem
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return Ok(());
    };
    let vk = parse_verifying_key(pem)
        .map_err(|_| anyhow::anyhow!("invalid DEFAULT_HOSPITAL_PUBLIC_KEY_PEM"))?;
    let pub_bytes = vk.to_bytes().to_vec();

    let hosp_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM hospital_registry WHERE agent_id = $1 LIMIT 1",
    )
    .bind(&state.config.default_hospital_agent_id)
    .fetch_optional(&state.db)
    .await?;

    let Some(hid) = hosp_id else {
        return Ok(());
    };

    sqlx::query(
        r#"
        INSERT INTO hospital_keys (id, hospital_id, key_id, public_key, algorithm, status, valid_from, valid_to)
        VALUES ($1, $2, $3, $4, 'ED25519', 'ACTIVE', now(), now() + interval '90 days')
        ON CONFLICT (key_id) DO UPDATE
        SET public_key = EXCLUDED.public_key, status = 'ACTIVE', valid_to = EXCLUDED.valid_to
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(hid)
    .bind(&state.config.default_hospital_key_id)
    .bind(pub_bytes)
    .execute(&state.db)
    .await?;

    tracing::info!(
        hospital_agent_id = %state.config.default_hospital_agent_id,
        key_id = %state.config.default_hospital_key_id,
        "bootstrapped default hospital Ed25519 public key"
    );
    Ok(())
}

/// Authenticates an inbound A2A envelope sender against `hospital_registry` and `hospital_keys`.
pub async fn authenticate_hospital_envelope(
    state: &AppState,
    env: &Envelope,
) -> AppResult<HospitalRecord> {
    let hospital = sqlx::query_as::<_, HospitalRecord>(
        r#"
        SELECT id, hospital_code, name, agent_id, agent_endpoint, http_endpoint,
               network_status, cashless_enabled, allowed_service_categories
        FROM hospital_registry
        WHERE agent_id = $1
        LIMIT 1
        "#,
    )
    .bind(&env.sender_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?
    .ok_or_else(|| {
        AppError::new(
            ErrorCode::AuthUnknownSender,
            "Requesting hospital agent is not registered.",
        )
    })?;

    if hospital.network_status == "SUSPENDED" {
        return Err(AppError::new(
            ErrorCode::AuthHospitalSuspended,
            "Requesting hospital is currently suspended from the network.",
        ));
    }

    let key_bytes: Vec<u8> = sqlx::query_scalar(
        r#"
        SELECT public_key
        FROM hospital_keys
        WHERE hospital_id = $1
          AND key_id = $2
          AND status IN ('ACTIVE', 'ROTATING')
          AND (valid_to IS NULL OR valid_to > now())
        LIMIT 1
        "#,
    )
    .bind(hospital.id)
    .bind(&env.key_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?
    .ok_or_else(|| {
        AppError::new(
            ErrorCode::AuthInvalidSignature,
            "Signing key is unknown, expired, or revoked.",
        )
    })?;

    let vk = verifying_key_from_slice(&key_bytes).map_err(|_| {
        AppError::new(
            ErrorCode::AuthInvalidSignature,
            "Registered public key material is malformed.",
        )
    })?;
    verify_envelope_signature(env, &vk)?;
    Ok(hospital)
}

#[derive(Debug, FromRow)]
struct LocalPolicyRow {
    id: Uuid,
    policy_number_enc: Vec<u8>,
    holder_name_enc: Vec<u8>,
    holder_dob_enc: Vec<u8>,
    status: String,
    valid_from: NaiveDate,
    valid_to: NaiveDate,
    sum_insured_minor: i64,
    grace_period_days: i32,
    plan_code: String,
    plan_name: String,
    coverage_terms: Value,
}

#[derive(Debug, FromRow)]
struct LocalBalanceRow {
    sum_insured_minor: i64,
    utilised_minor: i64,
    blocked_minor: i64,
    balance_minor: i64,
}

/// Evaluates an `ELIGIBILITY_REQUEST` against local Postgres policies or the configured PAS adapter.
pub async fn process_eligibility(
    state: &AppState,
    hospital: &HospitalRecord,
    msg_id: Uuid,
    consent_ref: &str,
    req: &A2aEligibilityRequest,
) -> AppResult<EligibilityResult> {
    let start = Instant::now();
    if req.policy_number.is_none() && req.member_id.is_none() && req.national_health_id.is_none() {
        return Err(AppError::bad_request(
            "At least one identifier (policy_number, member_id, or national_health_id) is required.",
        ));
    }

    let in_network = hospital.network_status == "IN_NETWORK";
    let cashless_allowed = in_network && hospital.cashless_enabled;
    let valid_until = Utc::now() + Duration::hours(24);
    let mut local_policy_id: Option<Uuid> = None;

    let query = PolicyQuery {
        policy_number: req.policy_number.clone(),
        member_id: req.member_id.clone(),
        national_health_id: req.national_health_id.clone(),
        patient_name: req.patient_name.clone(),
        date_of_birth: req.date_of_birth,
        phone_last4: req.phone_last4.clone(),
    };

    // 1. Try local PostgreSQL policy cache/table first, then fall back to configured PAS adapter.
    let resolved = if let Some(pnum) = req.policy_number.as_deref() {
        lookup_local_policy(state, pnum).await?
    } else {
        None
    };

    let (result, plan_code_opt, policy_ref_ext) = if let Some((lp_id, pol, prem, cov)) = resolved {
        local_policy_id = Some(lp_id);
        let res = build_eligibility_result(req, &pol, prem, cov, in_network, cashless_allowed, valid_until);
        (res, Some(pol.plan_code), Some(pol.policy_id))
    } else {
        match state.pas.lookup_policy(&query).await {
            Ok(pol) => {
                let ctx = CoverageContext {
                    service_category: req.service_category,
                    diagnosis_codes: req.diagnosis_codes.clone(),
                };
                let (prem, cov) = tokio::try_join!(
                    state.pas.premium_status(&pol.policy_id),
                    state.pas.coverage(&pol.policy_id, &ctx)
                )
                .map_err(|_| AppError::upstream("Insurer PAS system is temporarily unavailable."))?;
                let res = build_eligibility_result(
                    req,
                    &pol,
                    prem,
                    cov,
                    in_network,
                    cashless_allowed,
                    valid_until,
                );
                (res, Some(pol.plan_code), Some(pol.policy_id))
            }
            Err(AdapterError::NotFound) => {
                let res = EligibilityResult {
                    case_id: req.case_id.clone(),
                    eligibility_ref: None,
                    status: EligibilityStatus::NotFound,
                    policy_valid_from: None,
                    policy_valid_to: None,
                    premium_status: PremiumStatus::NotApplicable,
                    premium_paid_until: None,
                    plan_name: None,
                    sum_insured_minor: None,
                    balance_sum_insured_minor: 0,
                    room_rent_limit_minor: None,
                    copay_percent: None,
                    currency: Some(DEFAULT_CURRENCY.to_string()),
                    waiting_period_flags: Some(vec![]),
                    network_hospital: in_network,
                    cashless_allowed,
                    identity_match_score: Some(0.0),
                    reason_codes: vec!["POLICY_NOT_FOUND".to_string()],
                    valid_until,
                    received_at: Some(Utc::now()),
                    latency_ms: None,
                    escalation: None,
                };
                (res, None, None)
            }
            Err(AdapterError::Unavailable(_)) => {
                return Err(AppError::upstream(
                    "Insurer core policy system is currently unavailable.",
                ));
            }
            Err(_) => return Err(AppError::internal()),
        }
    };

    let elapsed_ms = start.elapsed().as_millis().min(i32::MAX as u128) as i32;
    let req_row_id = Uuid::now_v7();
    let dec_id = Uuid::now_v7();

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        r#"
        INSERT INTO incoming_requests (
            id, hospital_id, message_id, case_ref, request_type, urgency,
            received_at, responded_at, processing_ms, outcome
        )
        VALUES ($1,$2,$3,$4,'ELIGIBILITY',$5,now(),now(),$6,$7)
        "#,
    )
    .bind(req_row_id)
    .bind(hospital.id)
    .bind(msg_id)
    .bind(&req.case_id)
    .bind(req.urgency.as_str())
    .bind(elapsed_ms)
    .bind(result.status.as_str())
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    sqlx::query(
        r#"
        INSERT INTO eligibility_decisions (
            id, request_id, policy_id, policy_ref_external, status, premium_status,
            plan_code, plan_name, sum_insured_minor, balance_sum_insured_minor,
            identity_match_score, network_hospital, cashless_allowed,
            reason_codes, waiting_period_flags, valid_until
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11::numeric,$12,$13,$14,$15,$16)
        "#,
    )
    .bind(dec_id)
    .bind(req_row_id)
    .bind(local_policy_id)
    .bind(policy_ref_ext)
    .bind(result.status.as_str())
    .bind(result.premium_status.as_str())
    .bind(plan_code_opt)
    .bind(&result.plan_name)
    .bind(result.sum_insured_minor)
    .bind(result.balance_sum_insured_minor)
    .bind(result.identity_match_score)
    .bind(result.network_hospital)
    .bind(result.cashless_allowed)
    .bind(&result.reason_codes)
    .bind(result.waiting_period_flags.clone().unwrap_or_default())
    .bind(result.valid_until)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::Agent,
            actor_id: &state.config.agent_id,
            action: "ELIGIBILITY_DECIDED",
            entity_type: Some("eligibility"),
            entity_id: Some(dec_id),
            purpose: Some("INSURANCE_VERIFICATION"),
            consent_id: Uuid::parse_str(consent_ref).ok(),
            detail: json!({
                "hospital_id": hospital.id,
                "hospital_name": hospital.name,
                "case_ref": req.case_id,
                "status": result.status.as_str(),
                "reason_codes": result.reason_codes
            }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    let mut out = result;
    out.eligibility_ref = Some(dec_id.to_string());
    out.latency_ms = Some(elapsed_ms);
    Ok(out)
}

fn build_eligibility_result(
    req: &A2aEligibilityRequest,
    pol: &PolicyRecord,
    prem: carelink_core::PremiumRecord,
    cov: carelink_core::CoverageRecord,
    in_network: bool,
    cashless_allowed: bool,
    valid_until: DateTime<Utc>,
) -> EligibilityResult {
    let match_score = compute_identity_match(
        &req.patient_name,
        req.date_of_birth,
        req.phone_last4.as_deref(),
        &pol.holder_name,
        pol.holder_dob,
        pol.phone_last4.as_deref(),
    );

    let mut reason_codes = Vec::new();
    let status = if match_score < 0.70 {
        reason_codes.push("IDENTITY_MISMATCH".to_string());
        EligibilityStatus::IdentityMismatch
    } else {
        match pol.status.as_str() {
            "LAPSED" => {
                reason_codes.push("POLICY_LAPSED".to_string());
                EligibilityStatus::Lapsed
            }
            "INACTIVE" | "CANCELLED" => {
                reason_codes.push("POLICY_INACTIVE".to_string());
                EligibilityStatus::Inactive
            }
            "PENDING_APPROVAL" => {
                reason_codes.push("UNDERWRITING_PENDING".to_string());
                EligibilityStatus::PendingApproval
            }
            _ => match prem.status {
                PremiumStatus::Paid | PremiumStatus::NotApplicable => EligibilityStatus::Active,
                PremiumStatus::Grace => {
                    reason_codes.push("PREMIUM_IN_GRACE_PERIOD".to_string());
                    EligibilityStatus::GracePeriod
                }
                PremiumStatus::Overdue => {
                    reason_codes.push("PREMIUM_OVERDUE".to_string());
                    EligibilityStatus::Lapsed
                }
                PremiumStatus::Due => {
                    reason_codes.push("PREMIUM_DUE".to_string());
                    EligibilityStatus::GracePeriod
                }
            },
        }
    };

    if !in_network {
        reason_codes.push("HOSPITAL_OUT_OF_NETWORK".to_string());
    }
    if !cov.waiting_period_flags.is_empty() {
        reason_codes.extend(cov.waiting_period_flags.iter().cloned());
    }
    if !cov.exclusions_hit.is_empty() {
        reason_codes.push("EXCLUSION_FLAGGED".to_string());
    }

    EligibilityResult {
        case_id: req.case_id.clone(),
        eligibility_ref: None,
        status,
        policy_valid_from: Some(pol.valid_from),
        policy_valid_to: Some(pol.valid_to),
        premium_status: prem.status,
        premium_paid_until: prem.paid_until,
        plan_name: Some(pol.plan_name.clone()),
        sum_insured_minor: Some(cov.sum_insured_minor),
        balance_sum_insured_minor: cov.balance_minor.max(0),
        room_rent_limit_minor: cov.room_rent_limit_minor.or(pol.room_rent_limit_minor),
        copay_percent: Some(cov.copay_percent),
        currency: Some(DEFAULT_CURRENCY.to_string()),
        waiting_period_flags: Some(cov.waiting_period_flags),
        network_hospital: in_network,
        cashless_allowed,
        identity_match_score: Some((match_score * 1000.0).round() / 1000.0),
        reason_codes,
        valid_until,
        received_at: Some(Utc::now()),
        latency_ms: None,
        escalation: None,
    }
}

fn compute_identity_match(
    q_name: &str,
    q_dob: NaiveDate,
    q_phone: Option<&str>,
    h_name: &str,
    h_dob: NaiveDate,
    h_phone: Option<&str>,
) -> f64 {
    let mut score = 0.0;
    if q_dob == h_dob {
        score += 0.50;
    }
    let qn = normalize_identifier(q_name);
    let hn = normalize_identifier(h_name);
    if !qn.is_empty() && qn == hn {
        score += 0.40;
    } else {
        let q_tokens: Vec<String> = q_name
            .split_whitespace()
            .map(|w| w.trim_matches('.').to_ascii_uppercase())
            .filter(|w| !w.is_empty())
            .collect();
        let h_tokens: Vec<String> = h_name
            .split_whitespace()
            .map(|w| w.trim_matches('.').to_ascii_uppercase())
            .filter(|w| !w.is_empty())
            .collect();
        if let (Some(ql), Some(hl)) = (q_tokens.last(), h_tokens.last()) {
            if ql == hl && ql.len() >= 2 {
                score += 0.25;
            }
        }
    }
    if let (Some(qp), Some(hp)) = (q_phone, h_phone) {
        if qp == hp && qp.len() == 4 {
            score += 0.10;
        }
    } else {
        // When secondary phone is absent, avoid penalizing exact DOB + name matches.
        score += 0.10;
    }
    score.min(1.0)
}

async fn lookup_local_policy(
    state: &AppState,
    policy_number: &str,
) -> AppResult<
    Option<(
        Uuid,
        PolicyRecord,
        carelink_core::PremiumRecord,
        carelink_core::CoverageRecord,
    )>,
> {
    let bidx = state.cipher.blind_index("policy", policy_number);
    let row = sqlx::query_as::<_, LocalPolicyRow>(
        r#"
        SELECT p.id, p.policy_number_enc, p.holder_name_enc, p.holder_dob_enc,
               p.status, p.valid_from, p.valid_to, p.sum_insured_minor, p.grace_period_days,
               pl.code AS plan_code, pl.name AS plan_name, pl.coverage_terms
        FROM policies p
        JOIN plans pl ON pl.id = p.plan_id
        WHERE p.policy_number_bidx = $1
        LIMIT 1
        "#,
    )
    .bind(bidx)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let Some(r) = row else {
        return Ok(None);
    };

    let pnum = state
        .cipher
        .decrypt_str(&r.policy_number_enc, "policy:number")
        .unwrap_or_else(|_| policy_number.to_string());
    let holder_name = state
        .cipher
        .decrypt_str(&r.holder_name_enc, "policy:holder_name")
        .unwrap_or_default();
    let dob_str = state
        .cipher
        .decrypt_str(&r.holder_dob_enc, "policy:holder_dob")
        .unwrap_or_default();
    let holder_dob = NaiveDate::parse_from_str(&dob_str, "%Y-%m-%d").unwrap_or(r.valid_from);

    let room_rent = r
        .coverage_terms
        .get("room_rent_limit_minor")
        .and_then(|v| v.as_i64());
    let copay = r
        .coverage_terms
        .get("copay_percent")
        .and_then(|v| v.as_u64())
        .unwrap_or(10) as u32;

    let prem_row: Option<(String, Option<NaiveDate>, NaiveDate, i64)> = sqlx::query_as(
        "SELECT status, paid_until, due_date, amount_due_minor FROM premium_payments WHERE policy_id = $1 ORDER BY due_date DESC LIMIT 1",
    )
    .bind(r.id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let prem = match prem_row {
        Some((st, paid_until, due_date, due)) => carelink_core::PremiumRecord {
            status: PremiumStatus::from_str(&st).unwrap_or(PremiumStatus::Paid),
            paid_until,
            due_date: Some(due_date),
            amount_due_minor: due,
        },
        None => carelink_core::PremiumRecord {
            status: PremiumStatus::Paid,
            paid_until: Some(r.valid_to),
            due_date: None,
            amount_due_minor: 0,
        },
    };

    let bal_row = sqlx::query_as::<_, LocalBalanceRow>(
        r#"
        SELECT sum_insured_minor, utilised_minor, blocked_minor, balance_minor
        FROM coverage_balances
        WHERE policy_id = $1
        ORDER BY policy_year_end DESC
        LIMIT 1
        "#,
    )
    .bind(r.id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let cov = match bal_row {
        Some(b) => carelink_core::CoverageRecord {
            sum_insured_minor: b.sum_insured_minor,
            utilised_minor: b.utilised_minor,
            blocked_minor: b.blocked_minor,
            balance_minor: b.balance_minor,
            room_rent_limit_minor: room_rent,
            copay_percent: copay,
            exclusions_hit: vec![],
            waiting_period_flags: vec![],
        },
        None => carelink_core::CoverageRecord {
            sum_insured_minor: r.sum_insured_minor,
            utilised_minor: 0,
            blocked_minor: 0,
            balance_minor: r.sum_insured_minor,
            room_rent_limit_minor: room_rent,
            copay_percent: copay,
            exclusions_hit: vec![],
            waiting_period_flags: vec![],
        },
    };

    let pol = PolicyRecord {
        policy_id: r.id.to_string(),
        policy_number: pnum,
        member_id: None,
        plan_code: r.plan_code,
        plan_name: r.plan_name,
        holder_name,
        holder_dob,
        phone_last4: None,
        status: r.status,
        valid_from: r.valid_from,
        valid_to: r.valid_to,
        sum_insured_minor: r.sum_insured_minor,
        grace_period_days: r.grace_period_days,
        waiting_period_flags: vec![],
        room_rent_limit_minor: room_rent,
        copay_percent: copay,
    };

    Ok(Some((r.id, pol, prem, cov)))
}

#[derive(Debug, FromRow)]
struct ActiveRuleRow {
    slug: String,
    version_id: Uuid,
    definition: Value,
}

#[derive(Debug, FromRow)]
struct ThresholdRow {
    auto_approve_limit_minor: i64,
    risk_score_max: f64,
}

#[derive(Debug, FromRow)]
struct LastEligRow {
    policy_id: Option<Uuid>,
    status: String,
    premium_status: String,
    plan_code: Option<String>,
    plan_name: Option<String>,
    balance_sum_insured_minor: i64,
    waiting_period_flags: Vec<String>,
}

/// Evaluates a `PREAUTH_REQUEST`, executes deterministic rules + risk engine,
/// reserves approved `blocked_minor` atomically, and queues `NEEDS_REVIEW` cases.
pub async fn process_preauth(
    state: &AppState,
    hospital: &HospitalRecord,
    msg_id: Uuid,
    consent_ref: &str,
    req: &A2aPreAuthRequest,
) -> AppResult<PreAuthResponse> {
    let start = Instant::now();
    let in_network = hospital.network_status == "IN_NETWORK";
    let cashless_allowed = in_network && hospital.cashless_enabled;
    let policy_bidx = state.cipher.blind_index("policy", &req.policy_number);
    let policy_masked = mask_policy_number(&req.policy_number);
    let patient_disp = mask_patient_name(&req.patient_name);

    let last_elig = sqlx::query_as::<_, LastEligRow>(
        r#"
        SELECT ed.policy_id, ed.status, ed.premium_status, ed.plan_code, ed.plan_name,
               ed.balance_sum_insured_minor, ed.waiting_period_flags
        FROM eligibility_decisions ed
        JOIN incoming_requests ir ON ir.id = ed.request_id
        WHERE ir.case_ref = $1
        ORDER BY ed.created_at DESC
        LIMIT 1
        "#,
    )
    .bind(&req.case_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let (policy_id, elig_status, prem_status, plan_code, plan_name, balance_minor, wait_flags) =
        match last_elig {
            Some(e) => (
                e.policy_id,
                EligibilityStatus::from_str(&e.status).unwrap_or(EligibilityStatus::NeedsReview),
                PremiumStatus::from_str(&e.premium_status).unwrap_or(PremiumStatus::NotApplicable),
                e.plan_code.unwrap_or_else(|| "GOLD".to_string()),
                e.plan_name.unwrap_or_else(|| "Standard Plan".to_string()),
                e.balance_sum_insured_minor,
                e.waiting_period_flags,
            ),
            None => (
                None,
                EligibilityStatus::NeedsReview,
                PremiumStatus::NotApplicable,
                "GOLD".to_string(),
                "Standard Plan".to_string(),
                0,
                vec![],
            ),
        };

    let (auto_limit_minor, risk_score_max) =
        lookup_threshold(&state.db, &plan_code, req.service_category, req.urgency).await;

    // Risk engine (PRD I-6)
    let mut flags: Vec<(RiskFlagType, f64, Value)> = Vec::new();
    let recent_dup: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM preauth_cases WHERE policy_number_bidx = $1 AND created_at > now() - interval '7 days'",
    )
    .bind(&policy_bidx)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);
    if recent_dup > 0 {
        flags.push((
            RiskFlagType::DuplicateClaim,
            0.65,
            json!({ "prior_cases_7d": recent_dup }),
        ));
    }
    if elig_status == EligibilityStatus::IdentityMismatch {
        flags.push((
            RiskFlagType::IdentityMismatch,
            0.80,
            json!({ "case_ref": req.case_id }),
        ));
    }
    if req.estimated_amount_minor > auto_limit_minor.saturating_mul(2)
        || (balance_minor > 0 && req.estimated_amount_minor > balance_minor)
    {
        flags.push((
            RiskFlagType::UnusualPattern,
            0.45,
            json!({ "estimated_amount_minor": req.estimated_amount_minor, "auto_limit_minor": auto_limit_minor }),
        ));
    }
    let hosp_avg: Option<f64> = sqlx::query_scalar(
        "SELECT AVG(estimated_amount_minor)::float8 FROM preauth_cases WHERE hospital_id = $1 AND created_at > now() - interval '90 days'",
    )
    .bind(hospital.id)
    .fetch_one(&state.db)
    .await
    .ok()
    .flatten();
    if let Some(avg) = hosp_avg {
        if avg > 0.0 && (req.estimated_amount_minor as f64) > avg * 2.5 {
            flags.push((
                RiskFlagType::HospitalOutlier,
                0.35,
                json!({ "hospital_avg_minor": avg.round() as i64, "estimated_amount_minor": req.estimated_amount_minor }),
            ));
        }
    }

    let risk_score = flags
        .iter()
        .map(|(_, s, _)| *s)
        .fold(0.08_f64, f64::max)
        .min(0.99);

    let (rules, version_map) = load_active_preauth_rules(&state.db).await;
    let eval_ctx = PreAuthEvalContext {
        plan_code: plan_code.clone(),
        service_category: req.service_category,
        urgency: req.urgency,
        eligibility_status: elig_status,
        premium_status: prem_status,
        network_hospital: in_network,
        cashless_allowed,
        estimated_amount_minor: req.estimated_amount_minor,
        balance_minor,
        risk_score,
        auto_limit_minor,
        risk_score_max,
        emergency_flag: req.emergency_flag,
        waiting_period_active: !wait_flags.is_empty(),
    };
    let eval = evaluate_preauth_rules(&rules, &eval_ctx);
    let matched_version_id = eval
        .matched_rule_id
        .as_deref()
        .and_then(|slug| version_map.get(slug).copied());

    let approved_amount = match eval.decision {
        PreAuthDecisionType::Approved => Some(if balance_minor > 0 {
            req.estimated_amount_minor.min(balance_minor)
        } else {
            req.estimated_amount_minor
        }),
        PreAuthDecisionType::PartiallyApproved => {
            let cap = if balance_minor > 0 {
                auto_limit_minor.min(balance_minor)
            } else {
                auto_limit_minor
            };
            Some(cap.min(req.estimated_amount_minor))
        }
        _ => None,
    };
    let now = Utc::now();
    let valid_to = now + Duration::hours(eval.validity_hours as i64);
    let next_action = match eval.decision {
        PreAuthDecisionType::Approved | PreAuthDecisionType::PartiallyApproved => {
            NextAction::Proceed
        }
        PreAuthDecisionType::NeedsReview => NextAction::AwaitReview,
        PreAuthDecisionType::Rejected => NextAction::PatientPays,
    };
    let case_status = if eval.decision == PreAuthDecisionType::NeedsReview {
        "UNDER_REVIEW"
    } else {
        "DECIDED"
    };

    let diag_enc = state
        .cipher
        .encrypt_str(
            &serde_json::to_string(&req.diagnosis_codes).unwrap_or_else(|_| "[]".to_string()),
            "ins:preauth:diagnosis",
        )
        .map_err(|_| AppError::internal())?;
    let summary_enc = state
        .cipher
        .encrypt_str(&req.clinical_summary, "ins:preauth:summary")
        .map_err(|_| AppError::internal())?;

    let req_row_id = Uuid::now_v7();
    let preauth_case_id = Uuid::now_v7();
    let decision_id = Uuid::now_v7();
    let elapsed_ms = start.elapsed().as_millis().min(i32::MAX as u128) as i32;

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        r#"
        INSERT INTO incoming_requests (
            id, hospital_id, message_id, case_ref, request_type, urgency,
            received_at, responded_at, processing_ms, outcome
        )
        VALUES ($1,$2,$3,$4,'PREAUTH',$5,now(),now(),$6,$7)
        "#,
    )
    .bind(req_row_id)
    .bind(hospital.id)
    .bind(msg_id)
    .bind(&req.case_id)
    .bind(req.urgency.as_str())
    .bind(elapsed_ms)
    .bind(eval.decision.as_str())
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    sqlx::query(
        r#"
        INSERT INTO preauth_cases (
            id, request_id, hospital_id, case_ref, policy_id, policy_number_masked,
            policy_number_bidx, patient_display, plan_code, plan_name, service_category,
            urgency, eligibility_status, premium_status, balance_sum_insured_minor,
            auto_limit_minor, procedure_codes, diagnosis_codes_enc, estimated_amount_minor,
            expected_stay_days, treating_doctor_reg_no, clinical_summary_enc, documents,
            emergency_flag, risk_score, rule_trace, reason_codes, status
        )
        VALUES (
            $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25::numeric,$26,$27,$28
        )
        "#,
    )
    .bind(preauth_case_id)
    .bind(req_row_id)
    .bind(hospital.id)
    .bind(&req.case_id)
    .bind(policy_id)
    .bind(&policy_masked)
    .bind(&policy_bidx)
    .bind(&patient_disp)
    .bind(&plan_code)
    .bind(&plan_name)
    .bind(req.service_category.as_str())
    .bind(req.urgency.as_str())
    .bind(elig_status.as_str())
    .bind(prem_status.as_str())
    .bind(balance_minor)
    .bind(auto_limit_minor)
    .bind(&req.procedure_codes)
    .bind(diag_enc)
    .bind(req.estimated_amount_minor)
    .bind(req.expected_stay_days.max(1) as i32)
    .bind(&req.treating_doctor_reg_no)
    .bind(summary_enc)
    .bind(serde_json::to_value(&req.documents).unwrap_or_else(|_| json!([])))
    .bind(req.emergency_flag)
    .bind(risk_score)
    .bind(serde_json::to_value(&eval.trace).unwrap_or_else(|_| json!([])))
    .bind(&eval.reason_codes)
    .bind(case_status)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    // Atomically block approved amount when backed by a local coverage_balances row.
    if let (Some(pid), Some(amt)) = (policy_id, approved_amount) {
        if amt > 0 {
            let _ = sqlx::query(
                r#"
                UPDATE coverage_balances
                SET blocked_minor = blocked_minor + $2, updated_at = now()
                WHERE id = (
                    SELECT id FROM coverage_balances
                    WHERE policy_id = $1 AND balance_minor >= $2
                    ORDER BY policy_year_end DESC
                    LIMIT 1
                    FOR UPDATE
                )
                "#,
            )
            .bind(pid)
            .bind(amt)
            .execute(&mut *tx)
            .await;
        }
    }

    sqlx::query(
        r#"
        INSERT INTO preauth_decisions (
            id, preauth_case_id, decision, approved_amount_minor, conditions,
            reason_codes, decision_source, rule_version_id, valid_from, valid_to, decided_at
        )
        VALUES ($1,$2,$3,$4,'[]'::jsonb,$5,'AUTO_RULES',$6,$7,$8,$7)
        "#,
    )
    .bind(decision_id)
    .bind(preauth_case_id)
    .bind(eval.decision.as_str())
    .bind(approved_amount)
    .bind(&eval.reason_codes)
    .bind(matched_version_id)
    .bind(now)
    .bind(valid_to)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    for (ftype, score, detail) in &flags {
        sqlx::query(
            r#"
            INSERT INTO risk_flags (id, preauth_case_id, flag_type, score, detail)
            VALUES ($1,$2,$3,$4::numeric,$5)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(preauth_case_id)
        .bind(ftype.as_str())
        .bind(*score)
        .bind(detail)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
    }

    let mut review_id_opt = None;
    if eval.decision == PreAuthDecisionType::NeedsReview {
        let rid = Uuid::now_v7();
        let priority = if req.emergency_flag && req.estimated_amount_minor > auto_limit_minor {
            Severity::Critical
        } else if req.emergency_flag || risk_score >= 0.50 {
            Severity::High
        } else {
            Severity::Medium
        };
        let sla_mins = match priority {
            Severity::Critical => 15,
            Severity::High => 30,
            _ => 60,
        };
        let reason_str = if eval.reason_codes.is_empty() {
            "MANUAL_REVIEW_REQUIRED".to_string()
        } else {
            eval.reason_codes.join(", ")
        };
        sqlx::query(
            r#"
            INSERT INTO review_tasks (
                id, preauth_case_id, priority, status, sla_due_at, summary, reason
            )
            VALUES ($1,$2,$3,'OPEN',$4,$5,$6)
            "#,
        )
        .bind(rid)
        .bind(preauth_case_id)
        .bind(priority.as_str())
        .bind(now + Duration::minutes(sla_mins))
        .bind(format!(
            "{} — {} pre-auth ({} procedures) requires claims officer review.",
            hospital.name,
            req.service_category.as_str(),
            req.procedure_codes.len()
        ))
        .bind(&reason_str)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
        review_id_opt = Some(rid);
    }

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::Agent,
            actor_id: &state.config.agent_id,
            action: "PREAUTH_EVALUATED",
            entity_type: Some("preauth"),
            entity_id: Some(preauth_case_id),
            purpose: Some("PREAUTH"),
            consent_id: Uuid::parse_str(consent_ref).ok(),
            detail: json!({
                "hospital_id": hospital.id,
                "hospital_name": hospital.name,
                "case_ref": req.case_id,
                "decision": eval.decision.as_str(),
                "risk_score": risk_score,
                "review_id": review_id_opt
            }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    if let Some(rid) = review_id_opt {
        state
            .events
            .publish_durable(
                "escalation.raised",
                &json!({
                    "review_id": rid,
                    "preauth_case_id": preauth_case_id,
                    "hospital_id": hospital.id,
                    "reason_codes": eval.reason_codes
                }),
            )
            .await;
    }

    Ok(PreAuthResponse {
        case_id: req.case_id.clone(),
        preauth_id: preauth_case_id.to_string(),
        decision: eval.decision,
        approved_amount_minor: approved_amount,
        estimated_amount_minor: Some(req.estimated_amount_minor),
        currency: Some(DEFAULT_CURRENCY.to_string()),
        valid_from: Some(now),
        valid_to: Some(valid_to),
        conditions: Vec::new(),
        reason_codes: eval.reason_codes,
        requested_documents: None,
        decision_source: DecisionSource::AutoRules,
        reviewer_ref: None,
        next_action,
        decided_at: Some(now),
        procedure_codes: Some(req.procedure_codes.clone()),
        diagnosis_codes: None,
        expected_stay_days: Some(req.expected_stay_days),
        treating_doctor_reg_no: Some(req.treating_doctor_reg_no.clone()),
        clinical_summary: None,
    })
}

pub async fn lookup_threshold(
    pool: &PgPool,
    plan_code: &str,
    category: ServiceCategory,
    urgency: Urgency,
) -> (i64, f64) {
    let row = sqlx::query_as::<_, ThresholdRow>(
        r#"
        SELECT auto_approve_limit_minor, risk_score_max::float8 AS risk_score_max
        FROM thresholds
        WHERE UPPER(plan_id) = UPPER($1)
          AND service_category = $2
          AND urgency = $3
        ORDER BY updated_at DESC
        LIMIT 1
        "#,
    )
    .bind(plan_code)
    .bind(category.as_str())
    .bind(urgency.as_str())
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();

    match row {
        Some(t) => (t.auto_approve_limit_minor, t.risk_score_max),
        None => (25_000_000, 0.30),
    }
}

pub async fn load_active_preauth_rules(
    pool: &PgPool,
) -> (
    Vec<(String, RuleDefinition)>,
    std::collections::HashMap<String, Uuid>,
) {
    let rows = sqlx::query_as::<_, ActiveRuleRow>(
        r#"
        SELECT rs.slug, rv.id AS version_id, rv.definition
        FROM rule_sets rs
        JOIN rule_versions rv ON rv.rule_set_id = rs.id
        WHERE rs.is_active = true
          AND rs.kind = 'PREAUTH'
          AND rv.status = 'ACTIVE'
        ORDER BY rs.created_at ASC, rv.version DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let mut defs = Vec::new();
    let mut map = std::collections::HashMap::new();
    for r in rows {
        if map.contains_key(&r.slug) {
            continue;
        }
        if let Ok(def) = serde_json::from_value::<RuleDefinition>(r.definition) {
            map.insert(r.slug.clone(), r.version_id);
            defs.push((r.slug, def));
        }
    }
    (defs, map)
}
