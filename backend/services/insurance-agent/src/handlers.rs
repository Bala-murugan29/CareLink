use crate::a2a_push::push_to_hospital;
use crate::engine::{load_active_preauth_rules, lookup_threshold, HospitalRecord};
use crate::grpc_server::handle_inbound_envelope;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post, put},
    Json, Router,
};
use carelink_core::{
    append_audit_tx, evaluate_preauth_rules, validate_outbound_url, AuditWrite, AuthenticatedUser,
    PreAuthEvalContext,
};
use carelink_crypto::parse_verifying_key;
use carelink_proto::{Envelope, MessageType};
use carelink_types::*;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::FromRow;
use std::str::FromStr;
use uuid::Uuid;

pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/reviews", get(list_reviews))
        .route("/reviews/{review_id}", get(get_review))
        .route("/reviews/{review_id}/decision", post(submit_review_decision))
        .route("/hospitals", get(list_hospitals).post(register_hospital))
        .route("/hospitals/{hospital_id}/status", put(update_hospital_status))
        .route("/hospitals/{hospital_id}/keys", post(register_hospital_key))
        .route("/rules", get(list_rules).post(create_rule))
        .route("/rules/{rule_id}/versions", post(publish_rule_version))
        .route("/rules/simulate", post(simulate_rules))
        .route("/thresholds", get(list_thresholds).put(update_thresholds))
        .route("/flags", get(list_flags))
        .route("/audit/messages", get(search_audit_messages))
        .route("/metrics/summary", get(get_metrics_summary));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/metrics", get(metrics_handler))
        .route("/a2a/v1/envelope", post(a2a_json_envelope))
        .nest("/api/v1", api)
        .with_state(state)
}

async fn healthz(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.db)
        .await
        .is_ok();
    let status = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(HealthResponse {
            status: if db_ok { "ok" } else { "degraded" },
            service: "insurance-agent",
            version: env!("CARGO_PKG_VERSION"),
            database: if db_ok { "up" } else { "down" },
        }),
    )
}

async fn metrics_handler(State(state): State<AppState>) -> impl IntoResponse {
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        state.prometheus.render(),
    )
}

async fn a2a_json_envelope(
    State(state): State<AppState>,
    Json(body): Json<JsonEnvelope>,
) -> AppResult<Json<JsonEnvelope>> {
    let env = Envelope::try_from(body)?;
    let resp = handle_inbound_envelope(&state, env, None).await?;
    Ok(Json(JsonEnvelope::from(&resp)))
}

// ---------- Reviews ----------

#[derive(Debug, Deserialize)]
struct ListReviewsQuery {
    status: Option<String>,
    priority: Option<String>,
    hospital_id: Option<String>,
    q: Option<String>,
}

#[derive(Debug, FromRow)]
struct ReviewRow {
    review_id: Uuid,
    preauth_case_id: Uuid,
    case_ref: String,
    hospital_id: Uuid,
    hospital_name: String,
    patient_display: String,
    policy_number_masked: String,
    plan_name: String,
    service_category: String,
    procedure_codes: Vec<String>,
    diagnosis_codes_enc: Option<Vec<u8>>,
    clinical_summary_enc: Option<Vec<u8>>,
    estimated_amount_minor: i64,
    expected_stay_days: i32,
    treating_doctor_reg_no: Option<String>,
    emergency_flag: bool,
    documents: Value,
    eligibility_status: String,
    premium_status: String,
    balance_sum_insured_minor: i64,
    auto_limit_minor: i64,
    urgency: String,
    priority: String,
    risk_score: f64,
    reason: Option<String>,
    reason_codes: Vec<String>,
    rule_trace: Value,
    assigned_to: Option<String>,
    assignee_name: Option<String>,
    status: String,
    sla_due_at: DateTime<Utc>,
    summary: Option<String>,
    acknowledged: bool,
    repeat_count: i32,
    created_at: DateTime<Utc>,
    policy_id: Option<Uuid>,
}

fn row_to_review_task(r: &ReviewRow) -> ReviewTask {
    ReviewTask {
        review_id: r.review_id.to_string(),
        preauth_case_id: Some(r.preauth_case_id.to_string()),
        case_ref: Some(r.case_ref.clone()),
        hospital_id: r.hospital_id.to_string(),
        hospital_name: r.hospital_name.clone(),
        patient_display: r.patient_display.clone(),
        plan_name: Some(r.plan_name.clone()),
        procedure_summary: if r.procedure_codes.is_empty() {
            Some(r.service_category.clone())
        } else {
            Some(r.procedure_codes.join(", "))
        },
        estimated_amount_minor: r.estimated_amount_minor,
        urgency: Urgency::from_str(&r.urgency).unwrap_or(Urgency::Planned),
        priority: Severity::from_str(&r.priority).unwrap_or(Severity::Medium),
        risk_score: Some(r.risk_score),
        reason: r.reason.clone(),
        assigned_to: r.assigned_to.clone(),
        assignee_name: r.assignee_name.clone(),
        status: ReviewTaskStatus::from_str(&r.status).unwrap_or(ReviewTaskStatus::Open),
        sla_due_at: r.sla_due_at,
        summary: r.summary.clone(),
        acknowledged: Some(r.acknowledged),
        repeat_count: Some(r.repeat_count),
        created_at: r.created_at,
    }
}

async fn list_reviews(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(q): Query<ListReviewsQuery>,
) -> AppResult<Json<Vec<ReviewTask>>> {
    user.require_roles(&[
        UserRole::ClaimsOfficer,
        UserRole::InsurerAdmin,
        UserRole::RiskAnalyst,
        UserRole::Auditor,
        UserRole::OncallOfficer,
    ])?;

    let hosp_uuid = q
        .hospital_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let rows = sqlx::query_as::<_, ReviewRow>(
        r#"
        SELECT rt.id AS review_id, rt.preauth_case_id, pc.case_ref, pc.hospital_id,
               hr.name AS hospital_name, pc.patient_display, pc.policy_number_masked,
               pc.plan_name, pc.service_category, pc.procedure_codes,
               pc.diagnosis_codes_enc, pc.clinical_summary_enc,
               pc.estimated_amount_minor, pc.expected_stay_days,
               pc.treating_doctor_reg_no, pc.emergency_flag, pc.documents,
               pc.eligibility_status, pc.premium_status, pc.balance_sum_insured_minor,
               pc.auto_limit_minor, pc.urgency, rt.priority,
               pc.risk_score::float8 AS risk_score,
               rt.reason, pc.reason_codes, pc.rule_trace,
               rt.assigned_to, rt.assignee_name, rt.status, rt.sla_due_at,
               rt.summary, rt.acknowledged, rt.repeat_count, rt.created_at, pc.policy_id
        FROM review_tasks rt
        JOIN preauth_cases pc ON pc.id = rt.preauth_case_id
        JOIN hospital_registry hr ON hr.id = pc.hospital_id
        WHERE ($1::text IS NULL OR rt.status = $1)
          AND ($2::text IS NULL OR rt.priority = $2)
          AND ($3::uuid IS NULL OR pc.hospital_id = $3)
        ORDER BY
            CASE rt.priority
                WHEN 'CRITICAL' THEN 1
                WHEN 'HIGH' THEN 2
                WHEN 'MEDIUM' THEN 3
                ELSE 4
            END ASC,
            rt.sla_due_at ASC
        LIMIT 200
        "#,
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.priority.as_deref().filter(|s| !s.is_empty()))
    .bind(hosp_uuid)
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let search = q.q.as_deref().map(|s| s.trim().to_ascii_lowercase());
    let items = rows
        .iter()
        .map(row_to_review_task)
        .filter(|t| {
            let Some(term) = search.as_deref().filter(|s| !s.is_empty()) else {
                return true;
            };
            t.hospital_name.to_ascii_lowercase().contains(term)
                || t.patient_display.to_ascii_lowercase().contains(term)
                || t.case_ref
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(term)
                || t.reason
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(term)
        })
        .collect();
    Ok(Json(items))
}

#[derive(Debug, FromRow)]
struct FlagRow {
    id: Uuid,
    preauth_case_id: Uuid,
    hospital_name: String,
    patient_ref: String,
    flag_type: String,
    score: f64,
    detail: Value,
    created_at: DateTime<Utc>,
    reviewed_by: Option<String>,
    reviewed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct HospStatsRow {
    total_90d: i64,
    approved_90d: i64,
    avg_claim: Option<f64>,
}

async fn get_review(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(review_id): Path<Uuid>,
) -> AppResult<Json<ReviewDetail>> {
    user.require_roles(&[
        UserRole::ClaimsOfficer,
        UserRole::InsurerAdmin,
        UserRole::RiskAnalyst,
        UserRole::Auditor,
        UserRole::OncallOfficer,
    ])?;

    let r = sqlx::query_as::<_, ReviewRow>(
        r#"
        SELECT rt.id AS review_id, rt.preauth_case_id, pc.case_ref, pc.hospital_id,
               hr.name AS hospital_name, pc.patient_display, pc.policy_number_masked,
               pc.plan_name, pc.service_category, pc.procedure_codes,
               pc.diagnosis_codes_enc, pc.clinical_summary_enc,
               pc.estimated_amount_minor, pc.expected_stay_days,
               pc.treating_doctor_reg_no, pc.emergency_flag, pc.documents,
               pc.eligibility_status, pc.premium_status, pc.balance_sum_insured_minor,
               pc.auto_limit_minor, pc.urgency, rt.priority,
               pc.risk_score::float8 AS risk_score,
               rt.reason, pc.reason_codes, pc.rule_trace,
               rt.assigned_to, rt.assignee_name, rt.status, rt.sla_due_at,
               rt.summary, rt.acknowledged, rt.repeat_count, rt.created_at, pc.policy_id
        FROM review_tasks rt
        JOIN preauth_cases pc ON pc.id = rt.preauth_case_id
        JOIN hospital_registry hr ON hr.id = pc.hospital_id
        WHERE rt.id = $1
        "#,
    )
    .bind(review_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?
    .ok_or_else(|| AppError::not_found("Review task not found."))?;

    let flags = sqlx::query_as::<_, FlagRow>(
        r#"
        SELECT rf.id, rf.preauth_case_id, hr.name AS hospital_name,
               pc.policy_number_masked AS patient_ref, rf.flag_type,
               rf.score::float8 AS score, rf.detail, rf.created_at,
               rf.reviewed_by, rf.reviewed_at
        FROM risk_flags rf
        JOIN preauth_cases pc ON pc.id = rf.preauth_case_id
        JOIN hospital_registry hr ON hr.id = pc.hospital_id
        WHERE rf.preauth_case_id = $1
        ORDER BY rf.score DESC
        "#,
    )
    .bind(r.preauth_case_id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let stats = sqlx::query_as::<_, HospStatsRow>(
        r#"
        SELECT COUNT(*) AS total_90d,
               COUNT(*) FILTER (WHERE pd.decision IN ('APPROVED','PARTIALLY_APPROVED')) AS approved_90d,
               AVG(pc.estimated_amount_minor)::float8 AS avg_claim
        FROM preauth_cases pc
        LEFT JOIN LATERAL (
            SELECT decision FROM preauth_decisions WHERE preauth_case_id = pc.id ORDER BY decided_at DESC LIMIT 1
        ) pd ON true
        WHERE pc.hospital_id = $1 AND pc.created_at > now() - interval '90 days'
        "#,
    )
    .bind(r.hospital_id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(HospStatsRow {
        total_90d: 0,
        approved_90d: 0,
        avg_claim: None,
    });

    let open_flags: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) FROM risk_flags rf
        JOIN preauth_cases pc ON pc.id = rf.preauth_case_id
        WHERE pc.hospital_id = $1 AND rf.reviewed_at IS NULL
        "#,
    )
    .bind(r.hospital_id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);

    let diag = r
        .diagnosis_codes_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "ins:preauth:diagnosis").ok())
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok());
    let summary = r
        .clinical_summary_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "ins:preauth:summary").ok());
    let trace: Vec<RuleTraceStep> = serde_json::from_value(r.rule_trace.clone()).unwrap_or_default();
    let docs_count = r.documents.as_array().map(|a| a.len()).unwrap_or(0);

    let approval_rate = if stats.total_90d > 0 {
        Some(((stats.approved_90d as f64 / stats.total_90d as f64) * 1000.0).round() / 10.0)
    } else {
        None
    };

    Ok(Json(ReviewDetail {
        task: row_to_review_task(&r),
        policy_number_masked: r.policy_number_masked,
        policy_status: EligibilityStatus::from_str(&r.eligibility_status)
            .unwrap_or(EligibilityStatus::NeedsReview),
        premium_status: PremiumStatus::from_str(&r.premium_status)
            .unwrap_or(PremiumStatus::NotApplicable),
        balance_sum_insured_minor: r.balance_sum_insured_minor,
        waiting_period_summary: Some(if r.reason_codes.iter().any(|c| c.contains("WAIT")) {
            "Waiting period flag present".to_string()
        } else {
            "No active waiting period flags".to_string()
        }),
        auto_limit_minor: Some(r.auto_limit_minor),
        procedure_codes: Some(r.procedure_codes),
        diagnosis_codes: diag,
        expected_stay_days: Some(r.expected_stay_days.max(1) as u32),
        treating_doctor_reg_no: r.treating_doctor_reg_no,
        clinical_summary: summary,
        emergency_flag: Some(r.emergency_flag),
        documents_count: Some(docs_count),
        documents: None,
        agent_recommendation: Some(format!(
            "Review flagged due to: {}",
            if r.reason_codes.is_empty() {
                "manual review threshold".to_string()
            } else {
                r.reason_codes.join(", ")
            }
        )),
        reason_codes: Some(r.reason_codes),
        rule_trace: Some(trace),
        similar_past_cases: Some(Vec::new()),
        hospital_history: Some(HospitalHistoryStats {
            approval_rate_percent: approval_rate,
            avg_claim_minor: stats.avg_claim.map(|v| v.round() as i64),
            open_flags: Some(open_flags),
            total_cases_90d: Some(stats.total_90d),
        }),
        risk_flags: Some(
            flags
                .into_iter()
                .map(|f| RiskFlag {
                    id: f.id.to_string(),
                    preauth_case_id: f.preauth_case_id.to_string(),
                    hospital_name: Some(f.hospital_name),
                    patient_ref: Some(f.patient_ref),
                    flag_type: RiskFlagType::from_str(&f.flag_type)
                        .unwrap_or(RiskFlagType::UnusualPattern),
                    score: f.score,
                    detail: Some(f.detail),
                    created_at: f.created_at,
                    reviewed_by: f.reviewed_by,
                    reviewed_at: f.reviewed_at,
                })
                .collect(),
        ),
    }))
}

async fn submit_review_decision(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(review_id): Path<Uuid>,
    Json(req): Json<ReviewDecisionRequest>,
) -> AppResult<Json<ReviewDecisionResponse>> {
    user.require_roles(&[
        UserRole::ClaimsOfficer,
        UserRole::InsurerAdmin,
        UserRole::OncallOfficer,
    ])?;

    if req.decision == ReviewDecisionAction::Rejected
        && req.reason_code.as_deref().unwrap_or("").trim().is_empty()
        && req.remarks.trim().is_empty()
    {
        return Err(AppError::bad_request(
            "A rejection requires a reason code and remarks.",
        ));
    }
    if req.decision == ReviewDecisionAction::PartiallyApproved
        && req.approved_amount_minor.unwrap_or(0) <= 0
    {
        return Err(AppError::bad_request(
            "A partial approval requires a positive approved_amount_minor.",
        ));
    }

    let r: (Uuid, String, Uuid, Option<Uuid>, i64) = sqlx::query_as(
        r#"
        SELECT pc.id, pc.case_ref, pc.hospital_id, pc.policy_id, pc.estimated_amount_minor
        FROM review_tasks rt
        JOIN preauth_cases pc ON pc.id = rt.preauth_case_id
        WHERE rt.id = $1
        "#,
    )
    .bind(review_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?
    .ok_or_else(|| AppError::not_found("Review task not found."))?;
    let (preauth_case_id, case_ref, hospital_id, policy_id, estimated_minor) = r;

    let now = Utc::now();
    let valid_to = now + Duration::hours(72);
    let preauth_decision = match req.decision {
        ReviewDecisionAction::Approved => PreAuthDecisionType::Approved,
        ReviewDecisionAction::PartiallyApproved => PreAuthDecisionType::PartiallyApproved,
        ReviewDecisionAction::Rejected => PreAuthDecisionType::Rejected,
        ReviewDecisionAction::RequestInfo => PreAuthDecisionType::NeedsReview,
    };
    let approved_amt = match req.decision {
        ReviewDecisionAction::Approved => Some(req.approved_amount_minor.unwrap_or(estimated_minor)),
        ReviewDecisionAction::PartiallyApproved => req.approved_amount_minor,
        _ => None,
    };
    let reason_codes: Vec<String> = req
        .reason_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        r#"
        INSERT INTO preauth_decisions (
            id, preauth_case_id, decision, approved_amount_minor, conditions,
            reason_codes, remarks, decision_source, reviewer_subject, valid_from, valid_to, decided_at
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,'HUMAN_REVIEWED',$8,$9,$10,$9)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(preauth_case_id)
    .bind(preauth_decision.as_str())
    .bind(approved_amt)
    .bind(serde_json::to_value(&req.conditions).unwrap_or_else(|_| json!([])))
    .bind(&reason_codes)
    .bind(req.remarks.trim())
    .bind(&user.subject)
    .bind(now)
    .bind(valid_to)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    if let (Some(pid), Some(amt)) = (policy_id, approved_amt) {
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

    let task_status = if req.decision == ReviewDecisionAction::RequestInfo {
        ReviewTaskStatus::InProgress
    } else {
        ReviewTaskStatus::Done
    };
    sqlx::query(
        r#"
        UPDATE review_tasks
        SET status = $2,
            assigned_to = COALESCE(assigned_to, $3),
            completed_at = CASE WHEN $2 = 'DONE' THEN $4 ELSE completed_at END
        WHERE id = $1
        "#,
    )
    .bind(review_id)
    .bind(task_status.as_str())
    .bind(&user.subject)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    if task_status == ReviewTaskStatus::Done {
        sqlx::query(
            "UPDATE preauth_cases SET status = 'DECIDED', updated_at = now() WHERE id = $1",
        )
        .bind(preauth_case_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
        sqlx::query(
            "UPDATE risk_flags SET reviewed_by = $2, reviewed_at = $3 WHERE preauth_case_id = $1 AND reviewed_at IS NULL",
        )
        .bind(preauth_case_id)
        .bind(&user.subject)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
    }

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "REVIEW_DECIDED",
            entity_type: Some("review"),
            entity_id: Some(review_id),
            purpose: Some("CLAIMS_ADJUDICATION"),
            consent_id: None,
            detail: json!({
                "preauth_case_id": preauth_case_id,
                "decision": req.decision.as_str(),
                "approved_amount_minor": approved_amt
            }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    if req.notify_hospital {
        if let Ok(Some(hospital)) = sqlx::query_as::<_, HospitalRecord>(
            r#"
            SELECT id, hospital_code, name, agent_id, agent_endpoint, http_endpoint,
                   network_status, cashless_enabled, allowed_service_categories
            FROM hospital_registry WHERE id = $1
            "#,
        )
        .bind(hospital_id)
        .fetch_optional(&state.db)
        .await
        {
            let state_bg = state.clone();
            let reviewer = user.subject.clone();
            let conditions = req.conditions.clone();
            let remarks = req.remarks.clone();
            let decision_action = req.decision;
            tokio::spawn(async move {
                if decision_action == ReviewDecisionAction::RequestInfo {
                    let info = A2aInfoRequest {
                        case_id: case_ref.clone(),
                        preauth_id: Some(preauth_case_id.to_string()),
                        requested_documents: conditions,
                        remarks,
                    };
                    push_to_hospital(
                        &state_bg,
                        &hospital,
                        &case_ref,
                        MessageType::InfoRequest,
                        &info,
                    )
                    .await;
                } else {
                    let update = A2aStatusUpdate {
                        case_id: case_ref.clone(),
                        preauth: Some(PreAuthResponse {
                            case_id: case_ref.clone(),
                            preauth_id: preauth_case_id.to_string(),
                            decision: preauth_decision,
                            approved_amount_minor: approved_amt,
                            estimated_amount_minor: Some(estimated_minor),
                            currency: Some(DEFAULT_CURRENCY.to_string()),
                            valid_from: Some(now),
                            valid_to: Some(valid_to),
                            conditions,
                            reason_codes,
                            requested_documents: None,
                            decision_source: DecisionSource::HumanReviewed,
                            reviewer_ref: Some(reviewer),
                            next_action: match preauth_decision {
                                PreAuthDecisionType::Approved
                                | PreAuthDecisionType::PartiallyApproved => NextAction::Proceed,
                                PreAuthDecisionType::Rejected => NextAction::PatientPays,
                                PreAuthDecisionType::NeedsReview => NextAction::AwaitReview,
                            },
                            decided_at: Some(now),
                            procedure_codes: None,
                            diagnosis_codes: None,
                            expected_stay_days: None,
                            treating_doctor_reg_no: None,
                            clinical_summary: None,
                        }),
                        eligibility: None,
                        remarks: Some(remarks),
                        updated_at: now,
                    };
                    push_to_hospital(
                        &state_bg,
                        &hospital,
                        &case_ref,
                        MessageType::StatusUpdate,
                        &update,
                    )
                    .await;
                }
            });
        }
    }

    state
        .events
        .publish_durable(
            "escalation.resolved",
            &json!({ "review_id": review_id, "status": task_status.as_str() }),
        )
        .await;

    Ok(Json(ReviewDecisionResponse {
        review_id: review_id.to_string(),
        status: task_status,
        decided_at: now,
    }))
}

// ---------- Hospital Registry & Keys ----------

#[derive(Debug, FromRow)]
struct HospListRow {
    id: Uuid,
    hospital_code: String,
    name: String,
    registration_no: Option<String>,
    agent_id: String,
    network_status: String,
    cashless_enabled: bool,
    allowed_service_categories: Vec<String>,
    health_status: String,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct KeyRow {
    id: Uuid,
    hospital_id: Uuid,
    key_id: String,
    algorithm: String,
    status: String,
    valid_from: DateTime<Utc>,
    valid_to: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

async fn list_hospitals(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<HospitalRegistryEntry>>> {
    user.require_roles(&[
        UserRole::InsurerAdmin,
        UserRole::ClaimsOfficer,
        UserRole::RiskAnalyst,
        UserRole::Auditor,
    ])?;

    let rows = sqlx::query_as::<_, HospListRow>(
        r#"
        SELECT id, hospital_code, name, registration_no, agent_id, network_status,
               cashless_enabled, allowed_service_categories, health_status, updated_at
        FROM hospital_registry
        ORDER BY name ASC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let keys = sqlx::query_as::<_, KeyRow>(
        "SELECT id, hospital_id, key_id, algorithm, status, valid_from, valid_to, created_at FROM hospital_keys ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let items = rows
        .into_iter()
        .map(|h| {
            let h_keys: Vec<HospitalKey> = keys
                .iter()
                .filter(|k| k.hospital_id == h.id)
                .map(|k| HospitalKey {
                    id: k.id.to_string(),
                    key_id: k.key_id.clone(),
                    algorithm: k.algorithm.clone(),
                    status: KeyStatus::from_str(&k.status).unwrap_or(KeyStatus::Revoked),
                    valid_from: Some(k.valid_from),
                    valid_to: k.valid_to,
                    created_at: k.created_at,
                })
                .collect();
            let active = h_keys.iter().find(|k| k.status == KeyStatus::Active);
            HospitalRegistryEntry {
                id: h.id.to_string(),
                hospital_code: h.hospital_code,
                name: h.name,
                registration_no: h.registration_no,
                agent_id: Some(h.agent_id),
                network_status: HospitalNetworkStatus::from_str(&h.network_status)
                    .unwrap_or(HospitalNetworkStatus::OutOfNetwork),
                cashless_enabled: h.cashless_enabled,
                allowed_service_categories: Some(
                    h.allowed_service_categories
                        .iter()
                        .filter_map(|s| ServiceCategory::from_str(s).ok())
                        .collect(),
                ),
                health_status: PartnerHealthStatus::from_str(&h.health_status).ok(),
                active_key_id: active.map(|k| k.key_id.clone()),
                key_expires_at: active.and_then(|k| k.valid_to),
                keys: Some(h_keys),
                updated_at: Some(h.updated_at),
            }
        })
        .collect();
    Ok(Json(items))
}

async fn register_hospital(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(req): Json<RegisterHospitalRequest>,
) -> AppResult<(StatusCode, Json<HospitalRegistryEntry>)> {
    user.require_roles(&[UserRole::InsurerAdmin])?;
    if req.name.trim().is_empty()
        || req.hospital_code.trim().is_empty()
        || req.agent_id.trim().is_empty()
    {
        return Err(AppError::bad_request(
            "Hospital name, hospital_code, and agent_id are required.",
        ));
    }
    if let Some(ep) = req.agent_endpoint.as_deref().filter(|s| !s.trim().is_empty()) {
        validate_outbound_url(ep, state.config.app_env, true)
            .map_err(|_| AppError::bad_request("Invalid hospital agent endpoint URL."))?;
    }

    let id = Uuid::now_v7();
    let now = Utc::now();
    let cats: Vec<String> = if req.allowed_service_categories.is_empty() {
        vec![
            "INPATIENT".into(),
            "DAYCARE".into(),
            "OUTPATIENT".into(),
            "MATERNITY".into(),
            "ICU".into(),
            "EMERGENCY".into(),
        ]
    } else {
        req.allowed_service_categories
            .iter()
            .map(|c| c.as_str().to_string())
            .collect()
    };

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        r#"
        INSERT INTO hospital_registry (
            id, hospital_code, name, registration_no, agent_id, agent_endpoint,
            network_status, cashless_enabled, allowed_service_categories
        )
        VALUES ($1,$2,$3,$4,$5,$6,'IN_NETWORK',$7,$8)
        "#,
    )
    .bind(id)
    .bind(req.hospital_code.trim())
    .bind(req.name.trim())
    .bind(req.registration_no.trim())
    .bind(req.agent_id.trim())
    .bind(req.agent_endpoint.as_deref())
    .bind(req.cashless_enabled)
    .bind(&cats)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        if e.as_database_error().is_some_and(|d| d.is_unique_violation()) {
            AppError::conflict("Hospital code or agent_id is already registered.")
        } else {
            AppError::internal()
        }
    })?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "HOSPITAL_REGISTERED",
            entity_type: Some("hospital"),
            entity_id: Some(id),
            purpose: Some("NETWORK_ADMIN"),
            consent_id: None,
            detail: json!({ "hospital_code": req.hospital_code, "agent_id": req.agent_id }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok((
        StatusCode::CREATED,
        Json(HospitalRegistryEntry {
            id: id.to_string(),
            hospital_code: req.hospital_code,
            name: req.name,
            registration_no: Some(req.registration_no),
            agent_id: Some(req.agent_id),
            network_status: HospitalNetworkStatus::InNetwork,
            cashless_enabled: req.cashless_enabled,
            allowed_service_categories: Some(
                cats.iter()
                    .filter_map(|s| ServiceCategory::from_str(s).ok())
                    .collect(),
            ),
            health_status: Some(PartnerHealthStatus::Up),
            active_key_id: None,
            key_expires_at: None,
            keys: Some(vec![]),
            updated_at: Some(now),
        }),
    ))
}

async fn update_hospital_status(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(hospital_id): Path<Uuid>,
    Json(req): Json<UpdateHospitalStatusRequest>,
) -> AppResult<Json<HospitalRegistryEntry>> {
    user.require_roles(&[UserRole::InsurerAdmin])?;
    if req.reason.trim().len() < 3 {
        return Err(AppError::bad_request(
            "A reason is required to change hospital network status.",
        ));
    }

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    let updated = sqlx::query_as::<_, HospListRow>(
        r#"
        UPDATE hospital_registry
        SET network_status = COALESCE($2, network_status),
            cashless_enabled = COALESCE($3, cashless_enabled),
            updated_at = now()
        WHERE id = $1
        RETURNING id, hospital_code, name, registration_no, agent_id, network_status,
                  cashless_enabled, allowed_service_categories, health_status, updated_at
        "#,
    )
    .bind(hospital_id)
    .bind(req.network_status.map(|s| s.as_str()))
    .bind(req.cashless_enabled)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?
    .ok_or_else(|| AppError::not_found("Hospital not found."))?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "HOSPITAL_STATUS_UPDATED",
            entity_type: Some("hospital"),
            entity_id: Some(hospital_id),
            purpose: Some("NETWORK_ADMIN"),
            consent_id: None,
            detail: json!({
                "network_status": updated.network_status,
                "cashless_enabled": updated.cashless_enabled,
                "reason": req.reason.trim()
            }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok(Json(HospitalRegistryEntry {
        id: updated.id.to_string(),
        hospital_code: updated.hospital_code,
        name: updated.name,
        registration_no: updated.registration_no,
        agent_id: Some(updated.agent_id),
        network_status: HospitalNetworkStatus::from_str(&updated.network_status)
            .unwrap_or(HospitalNetworkStatus::OutOfNetwork),
        cashless_enabled: updated.cashless_enabled,
        allowed_service_categories: Some(
            updated
                .allowed_service_categories
                .iter()
                .filter_map(|s| ServiceCategory::from_str(s).ok())
                .collect(),
        ),
        health_status: PartnerHealthStatus::from_str(&updated.health_status).ok(),
        active_key_id: None,
        key_expires_at: None,
        keys: None,
        updated_at: Some(updated.updated_at),
    }))
}

async fn register_hospital_key(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(hospital_id): Path<Uuid>,
    Json(req): Json<RegisterHospitalKeyRequest>,
) -> AppResult<(StatusCode, Json<HospitalKey>)> {
    user.require_roles(&[UserRole::InsurerAdmin])?;
    if req.key_id.trim().is_empty() || !req.algorithm.eq_ignore_ascii_case("ED25519") {
        return Err(AppError::bad_request(
            "A non-empty key_id and ED25519 algorithm are required.",
        ));
    }
    let vk = parse_verifying_key(&req.public_key_pem)
        .map_err(|_| AppError::bad_request("Invalid Ed25519 public key PEM or base64."))?;
    let pub_bytes = vk.to_bytes().to_vec();
    let now = Utc::now();
    let valid_to = req.valid_to.unwrap_or_else(|| now + Duration::days(90));
    let id = Uuid::now_v7();

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    let exists: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM hospital_registry WHERE id = $1")
            .bind(hospital_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| AppError::internal())?;
    if exists.is_none() {
        return Err(AppError::not_found("Hospital not found."));
    }

    // Mark existing ACTIVE keys as ROTATING during zero-downtime key rotation window.
    sqlx::query(
        "UPDATE hospital_keys SET status = 'ROTATING' WHERE hospital_id = $1 AND status = 'ACTIVE'",
    )
    .bind(hospital_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    sqlx::query(
        r#"
        INSERT INTO hospital_keys (id, hospital_id, key_id, public_key, algorithm, status, valid_from, valid_to)
        VALUES ($1,$2,$3,$4,'ED25519','ACTIVE',$5,$6)
        "#,
    )
    .bind(id)
    .bind(hospital_id)
    .bind(req.key_id.trim())
    .bind(pub_bytes)
    .bind(now)
    .bind(valid_to)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        if e.as_database_error().is_some_and(|d| d.is_unique_violation()) {
            AppError::conflict("That key_id is already registered.")
        } else {
            AppError::internal()
        }
    })?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "HOSPITAL_KEY_REGISTERED",
            entity_type: Some("hospital"),
            entity_id: Some(hospital_id),
            purpose: Some("KEY_ROTATION"),
            consent_id: None,
            detail: json!({ "key_id": req.key_id, "reason": req.reason }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok((
        StatusCode::CREATED,
        Json(HospitalKey {
            id: id.to_string(),
            key_id: req.key_id,
            algorithm: "ED25519".to_string(),
            status: KeyStatus::Active,
            valid_from: Some(now),
            valid_to: Some(valid_to),
            created_at: now,
        }),
    ))
}

// ---------- Rules, Maker-Checker & Simulator ----------

#[derive(Debug, FromRow)]
struct RuleSetRow {
    id: Uuid,
    slug: String,
    name: String,
    kind: String,
    is_active: bool,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct RuleVersionRow {
    id: Uuid,
    rule_set_id: Uuid,
    version: i32,
    definition: Value,
    status: String,
    created_by: String,
    approved_by: Option<String>,
    effective_from: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

async fn list_rules(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<RuleSet>>> {
    user.require_roles(&[
        UserRole::InsurerAdmin,
        UserRole::ClaimsOfficer,
        UserRole::RiskAnalyst,
        UserRole::Auditor,
    ])?;

    let sets = sqlx::query_as::<_, RuleSetRow>(
        "SELECT id, slug, name, kind, is_active, created_at FROM rule_sets ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let versions = sqlx::query_as::<_, RuleVersionRow>(
        r#"
        SELECT id, rule_set_id, version, definition, status, created_by, approved_by, effective_from, created_at
        FROM rule_versions
        ORDER BY version DESC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let items = sets
        .into_iter()
        .map(|rs| {
            let r_vers: Vec<RuleVersion> = versions
                .iter()
                .filter(|v| v.rule_set_id == rs.id)
                .map(|v| RuleVersion {
                    id: Some(v.id.to_string()),
                    version: v.version,
                    status: RuleVersionStatus::from_str(&v.status)
                        .unwrap_or(RuleVersionStatus::Draft),
                    definition: v.definition.clone(),
                    created_by: Some(v.created_by.clone()),
                    approved_by: v.approved_by.clone(),
                    effective_from: v.effective_from,
                    created_at: Some(v.created_at),
                })
                .collect();
            let current = r_vers
                .iter()
                .find(|v| v.status == RuleVersionStatus::Active)
                .or_else(|| r_vers.first());
            let parsed_def =
                current.and_then(|v| serde_json::from_value::<RuleDefinition>(v.definition.clone()).ok());
            RuleSet {
                rule_id: rs.slug,
                name: rs.name,
                kind: RuleKind::from_str(&rs.kind).unwrap_or(RuleKind::Preauth),
                is_active: rs.is_active,
                current_version: current.map(|v| v.version),
                applies_to: parsed_def.as_ref().map(|d| d.applies_to.clone()),
                conditions: parsed_def.as_ref().map(|d| d.conditions.clone()),
                outcome: parsed_def.as_ref().map(|d| d.outcome.clone()),
                versions: Some(r_vers),
                created_at: Some(rs.created_at),
            }
        })
        .collect();
    Ok(Json(items))
}

async fn create_rule(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(req): Json<CreateRuleRequest>,
) -> AppResult<(StatusCode, Json<RuleSet>)> {
    user.require_roles(&[UserRole::InsurerAdmin])?;
    if req.name.trim().is_empty() {
        return Err(AppError::bad_request("Rule name is required."));
    }
    let slug = req
        .rule_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            req.name
                .trim()
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect()
        });
    let set_id = Uuid::now_v7();
    let ver_id = Uuid::now_v7();
    let now = Utc::now();
    let def = RuleDefinition {
        rule_id: Some(slug.clone()),
        applies_to: req.applies_to.clone().unwrap_or_default(),
        conditions: req.conditions.clone().unwrap_or_default(),
        outcome: req.outcome.clone().unwrap_or(RuleOutcome {
            decision: PreAuthDecisionType::Approved,
            validity_hours: Some(72),
            else_decision: Some(PreAuthDecisionType::NeedsReview),
        }),
    };
    let def_val = serde_json::to_value(&def).map_err(|_| AppError::internal())?;

    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        "INSERT INTO rule_sets (id, slug, name, kind, is_active) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(set_id)
    .bind(&slug)
    .bind(req.name.trim())
    .bind(req.kind.as_str())
    .bind(req.is_active)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        if e.as_database_error().is_some_and(|d| d.is_unique_violation()) {
            AppError::conflict("A rule with that rule_id already exists.")
        } else {
            AppError::internal()
        }
    })?;

    sqlx::query(
        r#"
        INSERT INTO rule_versions (id, rule_set_id, version, definition, status, created_by)
        VALUES ($1,$2,1,$3,'DRAFT',$4)
        "#,
    )
    .bind(ver_id)
    .bind(set_id)
    .bind(&def_val)
    .bind(&user.subject)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "RULE_CREATED",
            entity_type: Some("rule_set"),
            entity_id: Some(set_id),
            purpose: Some("RULE_GOVERNANCE"),
            consent_id: None,
            detail: json!({ "slug": slug, "kind": req.kind.as_str() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok((
        StatusCode::CREATED,
        Json(RuleSet {
            rule_id: slug,
            name: req.name,
            kind: req.kind,
            is_active: req.is_active,
            current_version: Some(1),
            applies_to: Some(def.applies_to),
            conditions: Some(def.conditions),
            outcome: Some(def.outcome),
            versions: Some(vec![RuleVersion {
                id: Some(ver_id.to_string()),
                version: 1,
                status: RuleVersionStatus::Draft,
                definition: def_val,
                created_by: Some(user.subject),
                approved_by: None,
                effective_from: None,
                created_at: Some(now),
            }]),
            created_at: Some(now),
        }),
    ))
}

async fn publish_rule_version(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(rule_id): Path<String>,
    Json(req): Json<PublishRuleVersionRequest>,
) -> AppResult<Json<RuleVersion>> {
    user.require_roles(&[UserRole::InsurerAdmin])?;

    let rule_set_id: Uuid = if let Ok(uid) = Uuid::parse_str(rule_id.trim()) {
        sqlx::query_scalar("SELECT id FROM rule_sets WHERE id = $1 OR slug = $2 LIMIT 1")
            .bind(uid)
            .bind(rule_id.trim())
            .fetch_optional(&state.db)
            .await
    } else {
        sqlx::query_scalar("SELECT id FROM rule_sets WHERE slug = $1 LIMIT 1")
            .bind(rule_id.trim())
            .fetch_optional(&state.db)
            .await
    }
    .map_err(|_| AppError::internal())?
    .ok_or_else(|| AppError::not_found("Rule set not found."))?;

    let target_status = req.status.unwrap_or(RuleVersionStatus::PendingApproval);
    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;

    if target_status == RuleVersionStatus::Active {
        // Maker-checker approval of latest DRAFT/PENDING_APPROVAL version (or specific version_id).
        let candidate = if let Some(vid) = req.version_id.as_deref().and_then(|s| Uuid::parse_str(s).ok()) {
            sqlx::query_as::<_, RuleVersionRow>(
                "SELECT id, rule_set_id, version, definition, status, created_by, approved_by, effective_from, created_at FROM rule_versions WHERE id = $1 AND rule_set_id = $2",
            )
            .bind(vid)
            .bind(rule_set_id)
            .fetch_optional(&mut *tx)
            .await
        } else {
            sqlx::query_as::<_, RuleVersionRow>(
                "SELECT id, rule_set_id, version, definition, status, created_by, approved_by, effective_from, created_at FROM rule_versions WHERE rule_set_id = $1 AND status IN ('DRAFT','PENDING_APPROVAL') ORDER BY version DESC LIMIT 1",
            )
            .bind(rule_set_id)
            .fetch_optional(&mut *tx)
            .await
        }
        .map_err(|_| AppError::internal())?
        .ok_or_else(|| AppError::bad_request("No pending draft version found to approve."))?;

        if candidate.created_by == user.subject {
            return Err(AppError::forbidden(
                "Maker-checker violation: a rule version must be approved by a different administrator than its creator.",
            ));
        }

        sqlx::query(
            "UPDATE rule_versions SET status = 'RETIRED' WHERE rule_set_id = $1 AND status = 'ACTIVE'",
        )
        .bind(rule_set_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;

        let now = Utc::now();
        sqlx::query(
            r#"
            UPDATE rule_versions
            SET status = 'ACTIVE', approved_by = $2, approval_note = $3, effective_from = $4
            WHERE id = $1
            "#,
        )
        .bind(candidate.id)
        .bind(&user.subject)
        .bind(&req.approval_note)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;

        append_audit_tx(
            &mut tx,
            AuditWrite {
                actor_type: ActorType::User,
                actor_id: &user.subject,
                action: "RULE_VERSION_ACTIVATED",
                entity_type: Some("rule_set"),
                entity_id: Some(rule_set_id),
                purpose: Some("RULE_GOVERNANCE"),
                consent_id: None,
                detail: json!({ "version": candidate.version, "maker": candidate.created_by }),
            },
        )
        .await?;
        tx.commit().await.map_err(|_| AppError::internal())?;

        return Ok(Json(RuleVersion {
            id: Some(candidate.id.to_string()),
            version: candidate.version,
            status: RuleVersionStatus::Active,
            definition: candidate.definition,
            created_by: Some(candidate.created_by),
            approved_by: Some(user.subject),
            effective_from: Some(now),
            created_at: Some(candidate.created_at),
        }));
    }

    // Create new DRAFT or PENDING_APPROVAL version.
    let def_val = req
        .definition
        .ok_or_else(|| AppError::bad_request("Rule definition JSON is required."))?;
    let next_ver: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) + 1 FROM rule_versions WHERE rule_set_id = $1",
    )
    .bind(rule_set_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    let ver_id = Uuid::now_v7();
    let now = Utc::now();
    sqlx::query(
        r#"
        INSERT INTO rule_versions (id, rule_set_id, version, definition, status, created_by, approval_note)
        VALUES ($1,$2,$3,$4,$5,$6,$7)
        "#,
    )
    .bind(ver_id)
    .bind(rule_set_id)
    .bind(next_ver)
    .bind(&def_val)
    .bind(target_status.as_str())
    .bind(&user.subject)
    .bind(&req.approval_note)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "RULE_VERSION_CREATED",
            entity_type: Some("rule_set"),
            entity_id: Some(rule_set_id),
            purpose: Some("RULE_GOVERNANCE"),
            consent_id: None,
            detail: json!({ "version": next_ver, "status": target_status.as_str() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok(Json(RuleVersion {
        id: Some(ver_id.to_string()),
        version: next_ver,
        status: target_status,
        definition: def_val,
        created_by: Some(user.subject),
        approved_by: None,
        effective_from: None,
        created_at: Some(now),
    }))
}

#[derive(Debug, FromRow)]
struct HistCaseRow {
    plan_code: String,
    service_category: String,
    urgency: String,
    eligibility_status: String,
    premium_status: String,
    estimated_amount_minor: i64,
    balance_sum_insured_minor: i64,
    risk_score: f64,
    emergency_flag: bool,
    prev_decision: Option<String>,
}

async fn simulate_rules(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(req): Json<RuleSimulationRequest>,
) -> AppResult<Json<RuleSimulationResponse>> {
    user.require_roles(&[
        UserRole::InsurerAdmin,
        UserRole::ClaimsOfficer,
        UserRole::RiskAnalyst,
    ])?;

    let (mut rules, _) = load_active_preauth_rules(&state.db).await;
    if let Some(target_id) = req.rule_id.as_deref().filter(|s| !s.trim().is_empty()) {
        rules.retain(|(slug, _)| slug == target_id);
    }

    let (auto_limit, risk_max) =
        lookup_threshold(&state.db, &req.plan, req.service_category, req.urgency).await;
    let ctx = PreAuthEvalContext {
        plan_code: req.plan.clone(),
        service_category: req.service_category,
        urgency: req.urgency,
        eligibility_status: req.eligibility_status,
        premium_status: req.premium_status,
        network_hospital: req.network_hospital,
        cashless_allowed: req.network_hospital,
        estimated_amount_minor: req.estimated_amount_minor,
        balance_minor: req.estimated_amount_minor.max(auto_limit),
        risk_score: req.risk_score,
        auto_limit_minor: auto_limit,
        risk_score_max: risk_max,
        emergency_flag: req.urgency == Urgency::Emergency,
        waiting_period_active: false,
    };
    let eval = evaluate_preauth_rules(&rules, &ctx);

    let batch_summary = if req.use_past_anonymized {
        let past = sqlx::query_as::<_, HistCaseRow>(
            r#"
            SELECT pc.plan_code, pc.service_category, pc.urgency, pc.eligibility_status,
                   pc.premium_status, pc.estimated_amount_minor, pc.balance_sum_insured_minor,
                   pc.risk_score::float8 AS risk_score, pc.emergency_flag,
                   (SELECT decision FROM preauth_decisions WHERE preauth_case_id = pc.id ORDER BY decided_at DESC LIMIT 1) AS prev_decision
            FROM preauth_cases pc
            ORDER BY pc.created_at DESC
            LIMIT 200
            "#,
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        let mut approve = 0i64;
        let mut review = 0i64;
        let mut reject = 0i64;
        let mut changed = 0i64;
        for h in &past {
            let cat = ServiceCategory::from_str(&h.service_category)
                .unwrap_or(ServiceCategory::Inpatient);
            let urg = Urgency::from_str(&h.urgency).unwrap_or(Urgency::Planned);
            let (lim, rmax) = lookup_threshold(&state.db, &h.plan_code, cat, urg).await;
            let hctx = PreAuthEvalContext {
                plan_code: h.plan_code.clone(),
                service_category: cat,
                urgency: urg,
                eligibility_status: EligibilityStatus::from_str(&h.eligibility_status)
                    .unwrap_or(EligibilityStatus::Active),
                premium_status: PremiumStatus::from_str(&h.premium_status)
                    .unwrap_or(PremiumStatus::Paid),
                network_hospital: true,
                cashless_allowed: true,
                estimated_amount_minor: h.estimated_amount_minor,
                balance_minor: h.balance_sum_insured_minor,
                risk_score: h.risk_score,
                auto_limit_minor: lim,
                risk_score_max: rmax,
                emergency_flag: h.emergency_flag,
                waiting_period_active: false,
            };
            let out = evaluate_preauth_rules(&rules, &hctx);
            match out.decision {
                PreAuthDecisionType::Approved | PreAuthDecisionType::PartiallyApproved => {
                    approve += 1
                }
                PreAuthDecisionType::NeedsReview => review += 1,
                PreAuthDecisionType::Rejected => reject += 1,
            }
            if h.prev_decision.as_deref() != Some(out.decision.as_str()) {
                changed += 1;
            }
        }
        Some(RuleBatchSummary {
            total_tested: past.len() as i64,
            would_approve: approve,
            would_review: review,
            would_reject: reject,
            changed_count: changed,
        })
    } else {
        None
    };

    Ok(Json(RuleSimulationResponse {
        decision: eval.decision,
        validity_hours: Some(eval.validity_hours),
        matched_rule_id: eval.matched_rule_id,
        trace: Some(eval.trace),
        batch_summary,
    }))
}

// ---------- Thresholds, Flags, Audit, Metrics ----------

#[derive(Debug, FromRow)]
struct ThresholdDbRow {
    id: Uuid,
    plan_id: String,
    plan_name: Option<String>,
    service_category: String,
    urgency: String,
    auto_approve_limit_minor: i64,
    risk_score_max: f64,
    valid_from: Option<NaiveDate>,
    valid_to: Option<NaiveDate>,
}

async fn list_thresholds(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<Threshold>>> {
    user.require_roles(&[
        UserRole::InsurerAdmin,
        UserRole::ClaimsOfficer,
        UserRole::RiskAnalyst,
        UserRole::Auditor,
    ])?;

    let rows = sqlx::query_as::<_, ThresholdDbRow>(
        r#"
        SELECT id, plan_id, plan_name, service_category, urgency,
               auto_approve_limit_minor, risk_score_max::float8 AS risk_score_max,
               valid_from, valid_to
        FROM thresholds
        ORDER BY plan_id, service_category, urgency
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let items = rows
        .into_iter()
        .map(|t| Threshold {
            id: t.id.to_string(),
            plan_id: t.plan_id,
            plan_name: t.plan_name,
            service_category: ServiceCategory::from_str(&t.service_category)
                .unwrap_or(ServiceCategory::Inpatient),
            urgency: Urgency::from_str(&t.urgency).unwrap_or(Urgency::Planned),
            auto_approve_limit_minor: t.auto_approve_limit_minor,
            risk_score_max: t.risk_score_max,
            valid_from: t.valid_from,
            valid_to: t.valid_to,
        })
        .collect();
    Ok(Json(items))
}

async fn update_thresholds(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(req): Json<UpdateThresholdsRequest>,
) -> AppResult<Json<UpdateThresholdsRequest>> {
    user.require_roles(&[UserRole::InsurerAdmin])?;
    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    let mut saved = Vec::with_capacity(req.items.len());
    for mut t in req.items {
        if t.auto_approve_limit_minor < 0 || !(0.0..=1.0).contains(&t.risk_score_max) {
            return Err(AppError::bad_request(
                "Threshold limit must be non-negative and risk_score_max between 0 and 1.",
            ));
        }
        let id = Uuid::parse_str(&t.id).unwrap_or_else(|_| Uuid::now_v7());
        sqlx::query(
            r#"
            INSERT INTO thresholds (id, plan_id, plan_name, service_category, urgency, auto_approve_limit_minor, risk_score_max, valid_from, valid_to, updated_at)
            VALUES ($1,$2,$3,$4,$5,$6,$7::numeric,$8,$9,now())
            ON CONFLICT (id) DO UPDATE
            SET plan_id = EXCLUDED.plan_id,
                plan_name = EXCLUDED.plan_name,
                service_category = EXCLUDED.service_category,
                urgency = EXCLUDED.urgency,
                auto_approve_limit_minor = EXCLUDED.auto_approve_limit_minor,
                risk_score_max = EXCLUDED.risk_score_max,
                valid_from = EXCLUDED.valid_from,
                valid_to = EXCLUDED.valid_to,
                updated_at = now()
            "#,
        )
        .bind(id)
        .bind(&t.plan_id)
        .bind(&t.plan_name)
        .bind(t.service_category.as_str())
        .bind(t.urgency.as_str())
        .bind(t.auto_approve_limit_minor)
        .bind(t.risk_score_max)
        .bind(t.valid_from)
        .bind(t.valid_to)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
        t.id = id.to_string();
        saved.push(t);
    }

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "THRESHOLDS_UPDATED",
            entity_type: Some("thresholds"),
            entity_id: None,
            purpose: Some("RULE_GOVERNANCE"),
            consent_id: None,
            detail: json!({ "count": saved.len() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;
    Ok(Json(UpdateThresholdsRequest { items: saved }))
}

#[derive(Debug, Deserialize)]
struct ListFlagsQuery {
    flag_type: Option<String>,
    reviewed: Option<String>,
}

async fn list_flags(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(q): Query<ListFlagsQuery>,
) -> AppResult<Json<Vec<RiskFlag>>> {
    user.require_roles(&[
        UserRole::RiskAnalyst,
        UserRole::InsurerAdmin,
        UserRole::ClaimsOfficer,
        UserRole::Auditor,
    ])?;

    let reviewed_bool = q.reviewed.as_deref().and_then(|s| match s {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    });

    let rows = sqlx::query_as::<_, FlagRow>(
        r#"
        SELECT rf.id, rf.preauth_case_id, hr.name AS hospital_name,
               pc.policy_number_masked AS patient_ref, rf.flag_type,
               rf.score::float8 AS score, rf.detail, rf.created_at,
               rf.reviewed_by, rf.reviewed_at
        FROM risk_flags rf
        JOIN preauth_cases pc ON pc.id = rf.preauth_case_id
        JOIN hospital_registry hr ON hr.id = pc.hospital_id
        WHERE ($1::text IS NULL OR rf.flag_type = $1)
          AND ($2::boolean IS NULL OR (rf.reviewed_at IS NOT NULL) = $2)
        ORDER BY rf.created_at DESC
        LIMIT 200
        "#,
    )
    .bind(q.flag_type.as_deref().filter(|s| !s.is_empty()))
    .bind(reviewed_bool)
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let items = rows
        .into_iter()
        .map(|f| RiskFlag {
            id: f.id.to_string(),
            preauth_case_id: f.preauth_case_id.to_string(),
            hospital_name: Some(f.hospital_name),
            patient_ref: Some(f.patient_ref),
            flag_type: RiskFlagType::from_str(&f.flag_type)
                .unwrap_or(RiskFlagType::UnusualPattern),
            score: f.score,
            detail: Some(f.detail),
            created_at: f.created_at,
            reviewed_by: f.reviewed_by,
            reviewed_at: f.reviewed_at,
        })
        .collect();
    Ok(Json(items))
}

#[derive(Debug, Deserialize)]
struct AuditQuery {
    hospital_id: Option<String>,
    patient_ref: Option<String>,
    from: Option<String>,
    to: Option<String>,
    action: Option<String>,
    officer: Option<String>,
    kind: Option<String>,
}

#[derive(Debug, FromRow)]
struct AuditRow {
    seq: i64,
    id: Uuid,
    occurred_at: DateTime<Utc>,
    actor_type: String,
    actor_id: String,
    action: String,
    entity_type: Option<String>,
    entity_id: Option<Uuid>,
    purpose: Option<String>,
    consent_id: Option<Uuid>,
    detail: Value,
    entry_hash: Vec<u8>,
}

async fn search_audit_messages(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(q): Query<AuditQuery>,
) -> AppResult<Json<Vec<AuditEntry>>> {
    user.require_roles(&[
        UserRole::Auditor,
        UserRole::InsurerAdmin,
        UserRole::RiskAnalyst,
        UserRole::ClaimsOfficer,
    ])?;

    let from_dt = q
        .from
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc));
    let to_dt = q
        .to
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc));
    let action_filter = q
        .action
        .as_deref()
        .or(q.kind.as_deref())
        .filter(|s| !s.trim().is_empty());

    let rows = sqlx::query_as::<_, AuditRow>(
        r#"
        SELECT seq, id, occurred_at, actor_type, actor_id, action,
               entity_type, entity_id, purpose, consent_id, detail, entry_hash
        FROM audit_log
        WHERE ($1::timestamptz IS NULL OR occurred_at >= $1)
          AND ($2::timestamptz IS NULL OR occurred_at <= $2)
          AND ($3::text IS NULL OR action ILIKE '%' || $3 || '%')
          AND ($4::text IS NULL OR actor_id ILIKE '%' || $4 || '%')
          AND ($5::text IS NULL OR detail::text ILIKE '%' || $5 || '%')
          AND ($6::text IS NULL OR detail::text ILIKE '%' || $6 || '%')
        ORDER BY seq DESC
        LIMIT 250
        "#,
    )
    .bind(from_dt)
    .bind(to_dt)
    .bind(action_filter)
    .bind(q.officer.as_deref().filter(|s| !s.trim().is_empty()))
    .bind(q.hospital_id.as_deref().filter(|s| !s.trim().is_empty()))
    .bind(q.patient_ref.as_deref().filter(|s| !s.trim().is_empty()))
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let items = rows
        .into_iter()
        .map(|r| {
            let hosp_name = r
                .detail
                .get("hospital_name")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            let pref = r
                .detail
                .get("case_ref")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned);
            AuditEntry {
                seq: Some(r.seq),
                id: r.id.to_string(),
                occurred_at: r.occurred_at,
                actor_type: ActorType::from_str(&r.actor_type).unwrap_or(ActorType::System),
                actor_id: r.actor_id,
                actor_name: None,
                action: r.action,
                entity_type: r.entity_type,
                entity_id: r.entity_id.map(|u| u.to_string()),
                purpose: r.purpose,
                consent_id: r.consent_id.map(|u| u.to_string()),
                hospital_name: hosp_name,
                patient_ref: pref,
                description: None,
                detail: Some(r.detail),
                entry_hash: Some(hex::encode(r.entry_hash)),
            }
        })
        .collect();
    Ok(Json(items))
}

#[derive(Debug, FromRow)]
struct MetricsAggRow {
    req_last_hour: i64,
    avg_ms: Option<f64>,
    auto_count: i64,
    total_preauth: i64,
}

#[derive(Debug, FromRow)]
struct DecisionBreakRow {
    decision: String,
    count: i64,
}

#[derive(Debug, FromRow)]
struct HeatmapRow {
    hospital_id: Uuid,
    name: String,
    health_status: String,
    vol_1h: i64,
    review_1h: i64,
}

async fn get_metrics_summary(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<InsurerMetricsSummary>> {
    user.require_roles(&[
        UserRole::ClaimsOfficer,
        UserRole::RiskAnalyst,
        UserRole::InsurerAdmin,
        UserRole::Auditor,
        UserRole::OncallOfficer,
    ])?;

    let agg = sqlx::query_as::<_, MetricsAggRow>(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE received_at > now() - interval '1 hour') AS req_last_hour,
            AVG(processing_ms)::float8 AS avg_ms,
            COUNT(*) FILTER (WHERE request_type = 'PREAUTH' AND outcome IN ('APPROVED','REJECTED')) AS auto_count,
            COUNT(*) FILTER (WHERE request_type = 'PREAUTH') AS total_preauth
        FROM incoming_requests
        "#,
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(MetricsAggRow {
        req_last_hour: 0,
        avg_ms: None,
        auto_count: 0,
        total_preauth: 0,
    });

    let (needs_review, sla_at_risk): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status IN ('OPEN','IN_PROGRESS')),
            COUNT(*) FILTER (WHERE status IN ('OPEN','IN_PROGRESS') AND sla_due_at < now() + interval '10 minutes')
        FROM review_tasks
        "#,
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or((0, 0));

    let (active_hospitals, total_hospitals): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE network_status = 'IN_NETWORK'), COUNT(*) FROM hospital_registry",
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or((0, 0));

    let open_flags: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM risk_flags WHERE reviewed_at IS NULL")
            .fetch_one(&state.db)
            .await
            .unwrap_or(0);

    let breakdown = sqlx::query_as::<_, DecisionBreakRow>(
        "SELECT decision, COUNT(*) AS count FROM preauth_decisions GROUP BY decision ORDER BY count DESC",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let heatmap = sqlx::query_as::<_, HeatmapRow>(
        r#"
        SELECT hr.id AS hospital_id, hr.name, hr.health_status,
               COUNT(ir.id) FILTER (WHERE ir.received_at > now() - interval '1 hour') AS vol_1h,
               COUNT(ir.id) FILTER (WHERE ir.received_at > now() - interval '1 hour' AND ir.outcome = 'NEEDS_REVIEW') AS review_1h
        FROM hospital_registry hr
        LEFT JOIN incoming_requests ir ON ir.hospital_id = hr.id
        GROUP BY hr.id, hr.name, hr.health_status
        ORDER BY vol_1h DESC, hr.name ASC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let rpm = ((agg.req_last_hour as f64 / 60.0) * 100.0).round() / 100.0;
    let auto_rate = if agg.total_preauth > 0 {
        Some(((agg.auto_count as f64 / agg.total_preauth as f64) * 1000.0).round() / 10.0)
    } else {
        None
    };

    Ok(Json(InsurerMetricsSummary {
        requests_per_minute: Some(rpm),
        auto_decision_rate_percent: auto_rate,
        avg_processing_ms: agg.avg_ms.map(|v| v.round()),
        needs_review_count: needs_review,
        sla_at_risk_count: sla_at_risk,
        active_hospitals,
        total_hospitals,
        open_flags_count: open_flags,
        throughput_series: Vec::new(),
        decision_breakdown: breakdown
            .into_iter()
            .map(|b| DecisionCount {
                decision: b.decision,
                count: b.count,
            })
            .collect(),
        hospital_heatmap: heatmap
            .into_iter()
            .map(|h| HospitalHeatmapItem {
                hospital_id: h.hospital_id.to_string(),
                name: h.name,
                status: PartnerHealthStatus::from_str(&h.health_status)
                    .unwrap_or(PartnerHealthStatus::Up),
                volume_1h: h.vol_1h,
                review_rate_percent: if h.vol_1h > 0 {
                    Some(((h.review_1h as f64 / h.vol_1h as f64) * 1000.0).round() / 10.0)
                } else {
                    Some(0.0)
                },
            })
            .collect(),
    }))
}
