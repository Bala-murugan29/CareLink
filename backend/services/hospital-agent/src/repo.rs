use crate::a2a_client::PartnerTarget;
use crate::state::AppState;
use carelink_core::{append_audit_tx, AuditWrite};
use carelink_types::*;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Debug, FromRow)]
struct PartnerRow {
    id: Uuid,
    name: String,
    agent_endpoint: String,
    http_endpoint: Option<String>,
    agent_id: String,
    public_key_id: Option<String>,
    public_key_pem: Option<String>,
    supports_versions: Vec<String>,
    health_status: String,
    median_latency_ms: Option<i32>,
    last_health_at: Option<DateTime<Utc>>,
    is_active: bool,
}

#[derive(Debug, FromRow)]
pub struct CaseRow {
    pub id: Uuid,
    pub hospital_id: Uuid,
    pub patient_id: Uuid,
    pub insurer_id: Uuid,
    pub insurer_name: String,
    pub insurer_agent_id: String,
    pub policy_number_enc: Vec<u8>,
    pub member_id_enc: Option<Vec<u8>>,
    pub full_name_enc: Vec<u8>,
    pub dob_enc: Vec<u8>,
    pub phone_enc: Option<Vec<u8>>,
    pub national_health_id_enc: Option<Vec<u8>>,
    pub urgency: String,
    pub service_category: String,
    pub admission_at: DateTime<Utc>,
    pub diagnosis_codes_enc: Option<Vec<u8>>,
    pub state: String,
    pub outcome: Option<String>,
    pub insurer_unreachable: bool,
    pub override_reason: Option<String>,
    pub override_by: Option<String>,
    pub override_at: Option<DateTime<Utc>>,
    pub created_by_subject: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Debug, FromRow)]
struct EligibilityRow {
    id: Uuid,
    case_id: Uuid,
    status: String,
    premium_status: String,
    plan_name: Option<String>,
    policy_valid_from: Option<NaiveDate>,
    policy_valid_to: Option<NaiveDate>,
    premium_paid_until: Option<NaiveDate>,
    sum_insured_minor: Option<i64>,
    balance_sum_insured_minor: i64,
    room_rent_limit_minor: Option<i64>,
    copay_percent: Option<i32>,
    waiting_period_flags: Vec<String>,
    network_hospital: bool,
    cashless_allowed: bool,
    identity_match_score: Option<f64>,
    reason_codes: Vec<String>,
    valid_until: DateTime<Utc>,
    received_at: Option<DateTime<Utc>>,
    latency_ms: Option<i32>,
}

#[derive(Debug, FromRow)]
struct PreAuthRow {
    req_id: Uuid,
    procedure_codes: Vec<String>,
    diagnosis_codes_enc: Option<Vec<u8>>,
    estimated_amount_minor: i64,
    expected_stay_days: i32,
    treating_doctor_reg_no: String,
    clinical_summary_enc: Option<Vec<u8>>,
    external_preauth_id: Option<String>,
    decision: Option<String>,
    approved_amount_minor: Option<i64>,
    valid_from: Option<DateTime<Utc>>,
    valid_to: Option<DateTime<Utc>>,
    conditions: Option<Value>,
    reason_codes: Option<Vec<String>>,
    requested_documents: Option<Vec<String>>,
    decision_source: Option<String>,
    reviewer_ref: Option<String>,
    next_action: Option<String>,
    decided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct ConsentRow {
    id: Uuid,
    case_id: Uuid,
    purpose: String,
    method: String,
    granted_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
    captured_by_subject: Option<String>,
}

#[derive(Debug, FromRow)]
struct DocRow {
    id: Uuid,
    kind: String,
    mime_type: String,
    size_bytes: i64,
    extraction_confidence: Option<f64>,
    uploaded_by_subject: Option<String>,
    uploaded_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct EventRow {
    id: Uuid,
    case_id: Uuid,
    from_state: Option<String>,
    to_state: String,
    actor_type: String,
    actor_id: Option<String>,
    direction: Option<String>,
    message_type: Option<String>,
    status: Option<String>,
    summary: Option<String>,
    detail: Value,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct EscalationRow {
    id: Uuid,
    case_id: Uuid,
    reason_code: String,
    severity: String,
    summary: String,
    what_agent_tried: Vec<String>,
    recommended_next_step: Option<String>,
    assigned_to: Option<Uuid>,
    assignee_name: Option<String>,
    status: String,
    sla_due_at: DateTime<Utc>,
    resolution: Option<String>,
    resolved_by_subject: Option<String>,
    created_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,
}

/// Ensures the default hospital row exists so migrations + fresh Docker startup work immediately.
pub async fn ensure_bootstrap_records(state: &AppState) -> anyhow::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO hospitals (id, name, registration_no, network_code, timezone, status)
        VALUES ($1, 'CareLink Hospital', 'REG-DEFAULT-001', 'NET-DEFAULT-01', 'Asia/Kolkata', 'ACTIVE')
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(state.config.default_hospital_id)
    .execute(&state.db)
    .await?;

    if let Some(pem) = state
        .config
        .default_insurer_public_key_pem
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        sqlx::query(
            r#"
            UPDATE insurer_partners
            SET public_key_pem = $1, public_key_id = $2, updated_at = now()
            WHERE agent_id = $3
            "#,
        )
        .bind(pem.trim())
        .bind(&state.config.default_insurer_key_id)
        .bind(&state.config.default_insurer_agent_id)
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

pub async fn resolve_partner(pool: &PgPool, id_or_agent: &str) -> AppResult<PartnerTarget> {
    let trimmed = id_or_agent.trim();
    let row = if let Ok(uid) = Uuid::parse_str(trimmed) {
        sqlx::query_as::<_, PartnerRow>(
            r#"
            SELECT id, name, agent_endpoint, http_endpoint, agent_id, public_key_id,
                   public_key_pem, supports_versions, health_status, median_latency_ms,
                   last_health_at, is_active
            FROM insurer_partners
            WHERE (id = $1 OR agent_id = $2) AND is_active = true
            LIMIT 1
            "#,
        )
        .bind(uid)
        .bind(trimmed)
        .fetch_optional(pool)
        .await
    } else {
        sqlx::query_as::<_, PartnerRow>(
            r#"
            SELECT id, name, agent_endpoint, http_endpoint, agent_id, public_key_id,
                   public_key_pem, supports_versions, health_status, median_latency_ms,
                   last_health_at, is_active
            FROM insurer_partners
            WHERE agent_id = $1 AND is_active = true
            LIMIT 1
            "#,
        )
        .bind(trimmed)
        .fetch_optional(pool)
        .await
    }
    .map_err(|e| {
        tracing::error!(error = %e, "partner lookup failed");
        AppError::internal()
    })?
    .ok_or_else(|| AppError::bad_request("Selected insurer partner is not configured or inactive."))?;

    Ok(PartnerTarget {
        id: row.id,
        agent_id: row.agent_id,
        grpc_endpoint: row.agent_endpoint,
        http_endpoint: row.http_endpoint,
        public_key_pem: row.public_key_pem,
    })
}

pub async fn list_partners(pool: &PgPool) -> AppResult<Vec<InsurerPartner>> {
    let rows = sqlx::query_as::<_, PartnerRow>(
        r#"
        SELECT id, name, agent_endpoint, http_endpoint, agent_id, public_key_id,
               public_key_pem, supports_versions, health_status, median_latency_ms,
               last_health_at, is_active
        FROM insurer_partners
        ORDER BY name ASC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "list_partners failed");
        AppError::internal()
    })?;

    Ok(rows
        .into_iter()
        .map(|r| InsurerPartner {
            id: r.id.to_string(),
            name: r.name,
            agent_endpoint: Some(r.agent_endpoint),
            agent_id: Some(r.agent_id),
            public_key_id: r.public_key_id,
            supports_versions: Some(r.supports_versions),
            health_status: PartnerHealthStatus::from_str(&r.health_status)
                .unwrap_or(PartnerHealthStatus::Down),
            last_health_at: r.last_health_at,
            median_latency_ms: r.median_latency_ms,
            is_active: r.is_active,
        })
        .collect())
}

pub async fn fetch_case_row(pool: &PgPool, tenant_id: Uuid, case_id: Uuid) -> AppResult<CaseRow> {
    sqlx::query_as::<_, CaseRow>(
        r#"
        SELECT c.id, c.hospital_id, c.patient_id, c.insurer_id,
               ip.name AS insurer_name, ip.agent_id AS insurer_agent_id,
               c.policy_number_enc, c.member_id_enc,
               p.full_name_enc, p.dob_enc, p.phone_enc, p.national_health_id_enc,
               c.urgency, c.service_category, c.admission_at, c.diagnosis_codes_enc,
               c.state, c.outcome, c.insurer_unreachable,
               c.override_reason, c.override_by, c.override_at, c.created_by_subject,
               c.created_at, c.updated_at, c.closed_at, c.version
        FROM verification_cases c
        JOIN patients p ON p.id = c.patient_id
        JOIN insurer_partners ip ON ip.id = c.insurer_id
        WHERE c.id = $1 AND c.hospital_id = $2
        "#,
    )
    .bind(case_id)
    .bind(tenant_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "fetch_case_row failed");
        AppError::internal()
    })?
    .ok_or_else(|| AppError::not_found("Verification case not found."))
}

pub async fn list_case_rows(
    pool: &PgPool,
    tenant_id: Uuid,
    status: Option<&str>,
    urgency: Option<&str>,
    date: Option<&str>,
    limit: i64,
) -> AppResult<Vec<CaseRow>> {
    sqlx::query_as::<_, CaseRow>(
        r#"
        SELECT c.id, c.hospital_id, c.patient_id, c.insurer_id,
               ip.name AS insurer_name, ip.agent_id AS insurer_agent_id,
               c.policy_number_enc, c.member_id_enc,
               p.full_name_enc, p.dob_enc, p.phone_enc, p.national_health_id_enc,
               c.urgency, c.service_category, c.admission_at, c.diagnosis_codes_enc,
               c.state, c.outcome, c.insurer_unreachable,
               c.override_reason, c.override_by, c.override_at, c.created_by_subject,
               c.created_at, c.updated_at, c.closed_at, c.version
        FROM verification_cases c
        JOIN patients p ON p.id = c.patient_id
        JOIN insurer_partners ip ON ip.id = c.insurer_id
        WHERE c.hospital_id = $1
          AND ($2::text IS NULL OR c.state = $2)
          AND ($3::text IS NULL OR c.urgency = $3)
          AND ($4::text IS NULL OR c.created_at::date = $4::date)
        ORDER BY c.created_at DESC
        LIMIT $5
        "#,
    )
    .bind(tenant_id)
    .bind(status.filter(|s| !s.is_empty()))
    .bind(urgency.filter(|s| !s.is_empty()))
    .bind(date.filter(|s| !s.is_empty() && NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()))
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "list_case_rows failed");
        AppError::internal()
    })
}

pub async fn hydrate_case(
    state: &AppState,
    row: &CaseRow,
    include_children: bool,
    mask_sensitive: bool,
) -> AppResult<VerificationCase> {
    let raw_name = state
        .cipher
        .decrypt_str(&row.full_name_enc, "patient:full_name")
        .unwrap_or_else(|_| "Patient".to_string());
    let raw_dob = state
        .cipher
        .decrypt_str(&row.dob_enc, "patient:dob")
        .ok();
    let raw_phone = row
        .phone_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "patient:phone").ok());
    let raw_nhid = row
        .national_health_id_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "patient:nhid").ok());
    let raw_policy = state
        .cipher
        .decrypt_str(&row.policy_number_enc, "case:policy_number")
        .unwrap_or_default();
    let raw_member = row
        .member_id_enc
        .as_deref()
        .and_then(|b| state.cipher.decrypt_str(b, "case:member_id").ok());

    let eligibility = fetch_latest_eligibility(&state.db, row.id).await?;
    let preauth = fetch_latest_preauth(state, row.id).await?;
    let consent = fetch_latest_consent(&state.db, row.id).await?;
    let escalations = fetch_escalations(
        &state.db,
        row.id,
        &mask_patient_name(&raw_name),
        &row.insurer_name,
        Urgency::from_str(&row.urgency).unwrap_or(Urgency::Planned),
    )
    .await?;

    let (documents, timeline) = if include_children {
        let docs = fetch_documents(&state.db, row.id).await?;
        let events = fetch_case_events(&state.db, row.id).await?;
        (Some(docs), Some(events))
    } else {
        (None, None)
    };

    let last_known_snapshot = if row.insurer_unreachable {
        let cache_key = snapshot_cache_key(state, &row.insurer_agent_id, &raw_policy);
        state.cache.get_json::<EligibilityResult>(&cache_key).await
    } else {
        None
    };

    let assignee_name = escalations
        .iter()
        .find(|e| matches!(e.status, EscalationStatus::Open | EscalationStatus::Acknowledged))
        .and_then(|e| e.assignee_name.clone());

    let initials = patient_initials(&raw_name);
    let patient_name = if mask_sensitive {
        mask_patient_name(&raw_name)
    } else {
        raw_name
    };
    let policy_number = if mask_sensitive {
        mask_policy_number(&raw_policy)
    } else {
        raw_policy
    };
    let phone = raw_phone.map(|p| if mask_sensitive { mask_phone(&p) } else { p });
    let date_of_birth = if mask_sensitive { None } else { raw_dob };
    let national_health_id = if mask_sensitive {
        raw_nhid.map(|_| "****-****-****".to_string())
    } else {
        raw_nhid
    };

    Ok(VerificationCase {
        case_id: row.id.to_string(),
        hospital_id: Some(row.hospital_id.to_string()),
        insurer_id: row.insurer_id.to_string(),
        insurer_name: Some(row.insurer_name.clone()),
        patient_name,
        patient_initials: Some(initials),
        date_of_birth,
        phone,
        national_health_id,
        policy_number,
        member_id: raw_member,
        urgency: Urgency::from_str(&row.urgency).unwrap_or(Urgency::Planned),
        service_category: ServiceCategory::from_str(&row.service_category)
            .unwrap_or(ServiceCategory::Inpatient),
        admission_datetime: row.admission_at,
        state: CaseState::from_str(&row.state).unwrap_or(CaseState::Created),
        outcome: row
            .outcome
            .as_deref()
            .and_then(|s| CaseOutcome::from_str(s).ok()),
        assignee_name,
        insurer_unreachable: Some(row.insurer_unreachable),
        last_known_snapshot,
        eligibility,
        preauth,
        consent,
        documents,
        timeline,
        escalations: Some(escalations),
        override_reason: row.override_reason.clone(),
        override_by: row.override_by.clone(),
        override_at: row.override_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
        closed_at: row.closed_at,
        version: Some(row.version),
    })
}

pub fn snapshot_cache_key(state: &AppState, insurer_agent_id: &str, policy_number: &str) -> String {
    let bidx = state.cipher.blind_index("policy", policy_number);
    let mut raw = Vec::new();
    raw.extend_from_slice(insurer_agent_id.as_bytes());
    raw.push(b':');
    raw.extend_from_slice(&bidx);
    format!("elig_snap:{}", carelink_crypto::sha256_hex(&raw))
}

async fn fetch_latest_eligibility(
    pool: &PgPool,
    case_id: Uuid,
) -> AppResult<Option<EligibilityResult>> {
    let row = sqlx::query_as::<_, EligibilityRow>(
        r#"
        SELECT id, case_id, status, premium_status, plan_name,
               policy_valid_from, policy_valid_to, premium_paid_until,
               sum_insured_minor, balance_sum_insured_minor, room_rent_limit_minor,
               copay_percent, waiting_period_flags, network_hospital, cashless_allowed,
               identity_match_score::float8 AS identity_match_score,
               reason_codes, valid_until, received_at, latency_ms
        FROM eligibility_checks
        WHERE case_id = $1
        ORDER BY received_at DESC NULLS LAST, sent_at DESC
        LIMIT 1
        "#,
    )
    .bind(case_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::internal())?;

    Ok(row.map(|r| EligibilityResult {
        case_id: r.case_id.to_string(),
        eligibility_ref: Some(r.id.to_string()),
        status: EligibilityStatus::from_str(&r.status).unwrap_or(EligibilityStatus::NeedsReview),
        policy_valid_from: r.policy_valid_from,
        policy_valid_to: r.policy_valid_to,
        premium_status: PremiumStatus::from_str(&r.premium_status)
            .unwrap_or(PremiumStatus::NotApplicable),
        premium_paid_until: r.premium_paid_until,
        plan_name: r.plan_name,
        sum_insured_minor: r.sum_insured_minor,
        balance_sum_insured_minor: r.balance_sum_insured_minor,
        room_rent_limit_minor: r.room_rent_limit_minor,
        copay_percent: r.copay_percent.map(|c| c.max(0) as u32),
        currency: Some(DEFAULT_CURRENCY.to_string()),
        waiting_period_flags: Some(r.waiting_period_flags),
        network_hospital: r.network_hospital,
        cashless_allowed: r.cashless_allowed,
        identity_match_score: r.identity_match_score,
        reason_codes: r.reason_codes,
        valid_until: r.valid_until,
        received_at: r.received_at,
        latency_ms: r.latency_ms,
        escalation: None,
    }))
}

async fn fetch_latest_preauth(
    state: &AppState,
    case_id: Uuid,
) -> AppResult<Option<PreAuthResponse>> {
    let row = sqlx::query_as::<_, PreAuthRow>(
        r#"
        SELECT r.id AS req_id, r.procedure_codes, r.diagnosis_codes_enc,
               r.estimated_amount_minor, r.expected_stay_days,
               r.treating_doctor_reg_no, r.clinical_summary_enc,
               d.external_preauth_id, d.decision, d.approved_amount_minor,
               d.valid_from, d.valid_to, d.conditions, d.reason_codes,
               d.requested_documents, d.decision_source, d.reviewer_ref,
               d.next_action, d.received_at AS decided_at
        FROM preauth_requests r
        LEFT JOIN LATERAL (
            SELECT * FROM preauth_decisions
            WHERE preauth_request_id = r.id
            ORDER BY received_at DESC
            LIMIT 1
        ) d ON true
        WHERE r.case_id = $1
        ORDER BY r.sent_at DESC
        LIMIT 1
        "#,
    )
    .bind(case_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    Ok(row.map(|r| {
        let diagnosis_codes = r
            .diagnosis_codes_enc
            .as_deref()
            .and_then(|b| state.cipher.decrypt_str(b, "preauth:diagnosis").ok())
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok());
        let clinical_summary = r
            .clinical_summary_enc
            .as_deref()
            .and_then(|b| state.cipher.decrypt_str(b, "preauth:summary").ok());
        let conditions = r
            .conditions
            .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
            .unwrap_or_default();
        PreAuthResponse {
            case_id: case_id.to_string(),
            preauth_id: r.external_preauth_id.unwrap_or_else(|| r.req_id.to_string()),
            decision: r
                .decision
                .as_deref()
                .and_then(|s| PreAuthDecisionType::from_str(s).ok())
                .unwrap_or(PreAuthDecisionType::NeedsReview),
            approved_amount_minor: r.approved_amount_minor,
            estimated_amount_minor: Some(r.estimated_amount_minor),
            currency: Some(DEFAULT_CURRENCY.to_string()),
            valid_from: r.valid_from,
            valid_to: r.valid_to,
            conditions,
            reason_codes: r.reason_codes.unwrap_or_default(),
            requested_documents: r.requested_documents,
            decision_source: r
                .decision_source
                .as_deref()
                .and_then(|s| DecisionSource::from_str(s).ok())
                .unwrap_or(DecisionSource::AutoRules),
            reviewer_ref: r.reviewer_ref,
            next_action: r
                .next_action
                .as_deref()
                .and_then(|s| NextAction::from_str(s).ok())
                .unwrap_or(NextAction::AwaitReview),
            decided_at: r.decided_at,
            procedure_codes: Some(r.procedure_codes),
            diagnosis_codes,
            expected_stay_days: Some(r.expected_stay_days.max(0) as u32),
            treating_doctor_reg_no: Some(r.treating_doctor_reg_no),
            clinical_summary,
        }
    }))
}

pub async fn fetch_latest_consent(pool: &PgPool, case_id: Uuid) -> AppResult<Option<ConsentRecord>> {
    let row = sqlx::query_as::<_, ConsentRow>(
        r#"
        SELECT id, case_id, purpose, method, granted_at, expires_at, revoked_at, captured_by_subject
        FROM consents
        WHERE case_id = $1
        ORDER BY granted_at DESC
        LIMIT 1
        "#,
    )
    .bind(case_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::internal())?;

    Ok(row.map(|r| ConsentRecord {
        id: r.id.to_string(),
        case_id: r.case_id.to_string(),
        purpose: ConsentPurpose::from_str(&r.purpose)
            .unwrap_or(ConsentPurpose::InsuranceVerification),
        method: ConsentMethod::from_str(&r.method).unwrap_or(ConsentMethod::Otp),
        granted_at: r.granted_at,
        expires_at: r.expires_at,
        revoked_at: r.revoked_at,
        captured_by: r.captured_by_subject,
    }))
}

async fn fetch_documents(pool: &PgPool, case_id: Uuid) -> AppResult<Vec<DocumentRef>> {
    let rows = sqlx::query_as::<_, DocRow>(
        r#"
        SELECT id, kind, mime_type, size_bytes,
               extraction_confidence::float8 AS extraction_confidence,
               uploaded_by_subject, uploaded_at
        FROM case_documents
        WHERE case_id = $1
        ORDER BY uploaded_at DESC
        "#,
    )
    .bind(case_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::internal())?;

    Ok(rows
        .into_iter()
        .map(|r| DocumentRef {
            id: r.id.to_string(),
            kind: DocumentKind::from_str(&r.kind).unwrap_or(DocumentKind::Other),
            file_name: Some(format!("{}.{}", r.kind.to_ascii_lowercase(), r.id)),
            mime_type: r.mime_type,
            size_bytes: r.size_bytes,
            extraction_confidence: r.extraction_confidence,
            uploaded_by: r.uploaded_by_subject,
            uploaded_at: r.uploaded_at,
        })
        .collect())
}

async fn fetch_case_events(pool: &PgPool, case_id: Uuid) -> AppResult<Vec<CaseEvent>> {
    let rows = sqlx::query_as::<_, EventRow>(
        r#"
        SELECT id, case_id, from_state, to_state, actor_type, actor_id,
               direction, message_type, status, summary, detail, created_at
        FROM case_events
        WHERE case_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(case_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::internal())?;

    Ok(rows
        .into_iter()
        .map(|r| CaseEvent {
            id: r.id.to_string(),
            case_id: r.case_id.to_string(),
            from_state: r
                .from_state
                .as_deref()
                .and_then(|s| CaseState::from_str(s).ok()),
            to_state: CaseState::from_str(&r.to_state).unwrap_or(CaseState::Created),
            actor_type: ActorType::from_str(&r.actor_type).unwrap_or(ActorType::System),
            actor_id: r.actor_id,
            direction: r.direction,
            message_type: r.message_type,
            status: r.status,
            summary: r.summary,
            detail: Some(r.detail),
            created_at: r.created_at,
        })
        .collect())
}

async fn fetch_escalations(
    pool: &PgPool,
    case_id: Uuid,
    patient_display: &str,
    insurer_name: &str,
    urgency: Urgency,
) -> AppResult<Vec<Escalation>> {
    let rows = sqlx::query_as::<_, EscalationRow>(
        r#"
        SELECT id, case_id, reason_code, severity, summary, what_agent_tried,
               recommended_next_step, assigned_to, assignee_name, status,
               sla_due_at, resolution, resolved_by_subject, created_at, resolved_at
        FROM escalations
        WHERE case_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(case_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::internal())?;

    Ok(rows
        .into_iter()
        .map(|r| Escalation {
            id: r.id.to_string(),
            case_id: r.case_id.to_string(),
            reason_code: r.reason_code,
            severity: Severity::from_str(&r.severity).unwrap_or(Severity::Medium),
            summary: r.summary,
            what_agent_tried: Some(r.what_agent_tried),
            recommended_next_step: r.recommended_next_step,
            assigned_to: r.assigned_to.map(|u| u.to_string()),
            assignee_name: r.assignee_name,
            status: EscalationStatus::from_str(&r.status).unwrap_or(EscalationStatus::Open),
            sla_due_at: r.sla_due_at,
            resolution: r.resolution,
            resolved_by: r.resolved_by_subject,
            patient_display: Some(patient_display.to_string()),
            insurer_name: Some(insurer_name.to_string()),
            urgency: Some(urgency),
            created_at: r.created_at,
            resolved_at: r.resolved_at,
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_case_event(
    pool: &PgPool,
    case_id: Uuid,
    from_state: Option<CaseState>,
    to_state: CaseState,
    actor_type: ActorType,
    actor_id: Option<&str>,
    direction: Option<&str>,
    message_type: Option<&str>,
    status: Option<&str>,
    summary: &str,
    detail: Value,
) {
    let _ = sqlx::query(
        r#"
        INSERT INTO case_events (
            id, case_id, from_state, to_state, actor_type, actor_id,
            direction, message_type, status, summary, detail
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(case_id)
    .bind(from_state.map(|s| s.as_str()))
    .bind(to_state.as_str())
    .bind(actor_type.as_str())
    .bind(actor_id)
    .bind(direction)
    .bind(message_type)
    .bind(status)
    .bind(summary)
    .bind(detail)
    .execute(pool)
    .await;
}

/// Inserts an escalation record and emits `escalation.raised` when a human decision is needed.
pub async fn create_escalation(
    state: &AppState,
    case_id: Uuid,
    reason_code: &str,
    severity: Severity,
    summary: &str,
    tried: Vec<String>,
    next_step: &str,
    sla_minutes: i64,
) -> AppResult<Uuid> {
    let esc_id = Uuid::now_v7();
    let sla_due = Utc::now() + Duration::minutes(sla_minutes.max(5));
    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        r#"
        INSERT INTO escalations (
            id, case_id, reason_code, severity, summary, what_agent_tried,
            recommended_next_step, status, sla_due_at
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,'OPEN',$8)
        "#,
    )
    .bind(esc_id)
    .bind(case_id)
    .bind(reason_code)
    .bind(severity.as_str())
    .bind(summary)
    .bind(&tried)
    .bind(next_step)
    .bind(sla_due)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::Agent,
            actor_id: &state.config.agent_id,
            action: "ESCALATION_RAISED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("EXCEPTION_HANDLING"),
            consent_id: None,
            detail: json!({ "escalation_id": esc_id, "reason_code": reason_code, "severity": severity.as_str() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    state
        .events
        .publish_durable(
            "escalation.raised",
            &json!({
                "escalation_id": esc_id,
                "case_id": case_id,
                "reason_code": reason_code,
                "severity": severity.as_str(),
                "sla_due_at": sla_due
            }),
        )
        .await;

    Ok(esc_id)
}

pub async fn load_escalation_policy(pool: &PgPool) -> Vec<EscalationPolicyRule> {
    let val: Option<Value> =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'escalation_policy'")
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    val.and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}
