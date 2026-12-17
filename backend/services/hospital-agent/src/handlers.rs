use crate::a2a_client::send_to_insurer;
use crate::grpc_server::handle_inbound_envelope;
use crate::orchestrator::{persist_preauth_decision, run_eligibility_flow};
use crate::repo::*;
use crate::state::AppState;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Multipart, Path, Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use bytes::Bytes;
use carelink_core::{
    append_audit_pool, append_audit_tx, check_idempotency, extract_idempotency_key,
    store_idempotency, validate_upload, AuditWrite, AuthMode, AuthenticatedUser, MAX_UPLOAD_BYTES,
};
use carelink_crypto::sha256_bytes;
use carelink_proto::{Envelope, MessageType};
use carelink_telemetry::RequestId;
use carelink_types::*;
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::FromRow;
use std::str::FromStr;
use uuid::Uuid;

pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/cases", post(create_case).get(list_cases))
        .route("/cases/{case_id}", get(get_case))
        .route("/cases/{case_id}/consent", post(record_consent))
        .route("/cases/{case_id}/consent/revoke", post(revoke_consent))
        .route("/cases/{case_id}/verify", post(reverify_eligibility))
        .route("/cases/{case_id}/preauth", post(submit_preauth))
        .route(
            "/cases/{case_id}/documents",
            post(upload_document).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES + 256 * 1024)),
        )
        .route("/cases/{case_id}/override", post(emergency_override))
        .route(
            "/cases/{case_id}/escalations/{id}/resolve",
            post(resolve_escalation),
        )
        .route("/cases/{case_id}/audit", get(get_case_audit))
        .route("/cases/{case_id}/reveal", post(reveal_field))
        .route("/cases/{case_id}/access-history", get(get_access_history))
        .route(
            "/scan/policy-card",
            post(scan_policy_card).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES + 256 * 1024)),
        )
        .route("/insurers", get(list_insurers))
        .route("/dashboard/summary", get(get_dashboard_summary))
        .route(
            "/settings/escalation-policy",
            get(get_escalation_policy).put(update_escalation_policy),
        )
        .route(
            "/oncall/rosters",
            get(list_oncall_rosters).post(save_oncall_roster),
        )
        .route("/ws", get(ws_handler));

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
            service: "hospital-agent",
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
    let resp = handle_inbound_envelope(&state, env).await?;
    Ok(Json(JsonEnvelope::from(&resp)))
}

async fn create_case(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    req_id: Option<Extension<RequestId>>,
    body: Bytes,
) -> AppResult<Response> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
    ])?;

    let idem_key = extract_idempotency_key(&headers);
    if let Some(key) = &idem_key {
        if let Some(cached) =
            check_idempotency(&state.db, key, "hospital:create_case", &body).await?
        {
            return Ok(cached);
        }
    }

    let req: CreateCaseRequest = serde_json::from_slice(&body)
        .map_err(|_| AppError::bad_request("Invalid create case JSON payload."))?;
    if req.patient.full_name.trim().is_empty() || req.patient.full_name.len() > 200 {
        return Err(AppError::bad_request("Patient full name is required."));
    }
    let policy_clean = req.insurance.policy_number.trim();
    if policy_clean.is_empty() || policy_clean.len() > 64 {
        return Err(AppError::bad_request(
            "Policy number must be between 1 and 64 characters.",
        ));
    }

    let partner = resolve_partner(&state.db, &req.insurance.insurer_id).await?;
    let case_id = Uuid::now_v7();
    let patient_id = Uuid::now_v7();
    let trace_id = req_id
        .map(|Extension(r)| r.0)
        .unwrap_or_else(|| Uuid::now_v7().to_string());

    let name_enc = state
        .cipher
        .encrypt_str(req.patient.full_name.trim(), "patient:full_name")
        .map_err(|_| AppError::internal())?;
    let dob_str = req.patient.date_of_birth.format("%Y-%m-%d").to_string();
    let dob_enc = state
        .cipher
        .encrypt_str(&dob_str, "patient:dob")
        .map_err(|_| AppError::internal())?;
    let phone_enc = req
        .patient
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| state.cipher.encrypt_str(s, "patient:phone"))
        .transpose()
        .map_err(|_| AppError::internal())?;
    let phone_bidx = req
        .patient
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| state.cipher.blind_index("phone", s));
    let nhid_enc = req
        .patient
        .national_health_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| state.cipher.encrypt_str(s, "patient:nhid"))
        .transpose()
        .map_err(|_| AppError::internal())?;
    let nhid_bidx = req
        .patient
        .national_health_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| state.cipher.blind_index("nhid", s));

    let policy_enc = state
        .cipher
        .encrypt_str(policy_clean, "case:policy_number")
        .map_err(|_| AppError::internal())?;
    let policy_bidx = state.cipher.blind_index("policy", policy_clean);
    let member_enc = req
        .insurance
        .member_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| state.cipher.encrypt_str(s, "case:member_id"))
        .transpose()
        .map_err(|_| AppError::internal())?;
    let diag_enc = if req.diagnosis_codes.is_empty() {
        None
    } else {
        let s = serde_json::to_string(&req.diagnosis_codes).unwrap_or_else(|_| "[]".to_string());
        Some(
            state
                .cipher
                .encrypt_str(&s, "case:diagnosis")
                .map_err(|_| AppError::internal())?,
        )
    };

    let initial_state = if req.consent.captured {
        CaseState::EligibilitySent
    } else {
        CaseState::ConsentPending
    };

    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO patients (
            id, hospital_id, full_name_enc, dob_enc, phone_enc, phone_bidx,
            national_health_id_enc, national_health_id_bidx
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
        "#,
    )
    .bind(patient_id)
    .bind(user.tenant_id)
    .bind(name_enc)
    .bind(dob_enc)
    .bind(phone_enc)
    .bind(phone_bidx)
    .bind(nhid_enc)
    .bind(nhid_bidx)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "insert patient failed");
        AppError::internal()
    })?;

    sqlx::query(
        r#"
        INSERT INTO verification_cases (
            id, hospital_id, patient_id, insurer_id, policy_number_enc, policy_number_bidx,
            member_id_enc, urgency, service_category, admission_at, diagnosis_codes_enc,
            state, created_by_subject
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
        "#,
    )
    .bind(case_id)
    .bind(user.tenant_id)
    .bind(patient_id)
    .bind(partner.id)
    .bind(policy_enc)
    .bind(policy_bidx)
    .bind(member_enc)
    .bind(req.urgency.as_str())
    .bind(req.service_category.as_str())
    .bind(req.admission_datetime)
    .bind(diag_enc)
    .bind(initial_state.as_str())
    .bind(&user.subject)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "insert verification_case failed");
        AppError::internal()
    })?;

    let mut consent_id_opt = None;
    if req.consent.captured {
        let cid = Uuid::now_v7();
        let evidence_raw = format!(
            "{}:{}:{}:{}",
            case_id,
            req.consent.method.as_str(),
            Utc::now().to_rfc3339(),
            req.consent.note.as_deref().unwrap_or("")
        );
        sqlx::query(
            r#"
            INSERT INTO consents (
                id, case_id, patient_id, purpose, method, evidence_hash,
                captured_by_subject, granted_at, expires_at
            )
            VALUES ($1,$2,$3,'INSURANCE_VERIFICATION',$4,$5,$6,now(),now() + interval '7 days')
            "#,
        )
        .bind(cid)
        .bind(case_id)
        .bind(patient_id)
        .bind(req.consent.method.as_str())
        .bind(sha256_bytes(evidence_raw.as_bytes()))
        .bind(&user.subject)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
        consent_id_opt = Some(cid);
    }

    sqlx::query(
        r#"
        INSERT INTO case_events (id, case_id, from_state, to_state, actor_type, actor_id, summary, detail)
        VALUES ($1,$2,NULL,$3,'USER',$4,'Verification case created.',$5)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(case_id)
    .bind(initial_state.as_str())
    .bind(&user.subject)
    .bind(json!({ "urgency": req.urgency.as_str(), "consent_captured": req.consent.captured }))
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "CASE_CREATED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("ADMISSION_VERIFICATION"),
            consent_id: consent_id_opt,
            detail: json!({
                "urgency": req.urgency.as_str(),
                "service_category": req.service_category.as_str(),
                "insurer_agent_id": partner.agent_id
            }),
        },
    )
    .await?;

    sqlx::query(
        "INSERT INTO outbox_events (id, subject, payload) VALUES ($1, 'hospital.case.created', $2)",
    )
    .bind(Uuid::now_v7())
    .bind(json!({ "case_id": case_id, "hospital_id": user.tenant_id }))
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    tx.commit().await.map_err(|_| AppError::internal())?;

    state
        .events
        .publish_durable("hospital.case.created", &json!({ "case_id": case_id }))
        .await;

    if let Some(cid) = consent_id_opt {
        let state_bg = state.clone();
        let tenant = user.tenant_id;
        let a2a_idem = idem_key
            .clone()
            .unwrap_or_else(|| format!("elig:{case_id}"));
        tokio::spawn(async move {
            run_eligibility_flow(state_bg, tenant, case_id, cid, trace_id, a2a_idem).await;
        });
    }

    let payload = CreateCaseResponse {
        case_id: case_id.to_string(),
        status: initial_state,
        eta_seconds: 8,
        links: CaseLinks {
            self_link: format!("/api/v1/cases/{case_id}"),
            ws: format!("/api/v1/ws?case={case_id}"),
        },
    };
    if let Some(key) = &idem_key {
        store_idempotency(
            &state.db,
            key,
            "hospital:create_case",
            &body,
            StatusCode::ACCEPTED,
            &payload,
        )
        .await;
    }

    Ok((StatusCode::ACCEPTED, Json(payload)).into_response())
}

#[derive(Debug, Deserialize)]
struct ListCasesQuery {
    status: Option<String>,
    date: Option<String>,
    urgency: Option<String>,
    assignee: Option<String>,
    q: Option<String>,
    limit: Option<i64>,
}

async fn list_cases(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<ListCasesQuery>,
) -> AppResult<Json<Vec<VerificationCase>>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::Auditor,
        UserRole::OncallOfficer,
    ])?;

    let rows = list_case_rows(
        &state.db,
        user.tenant_id,
        query.status.as_deref(),
        query.urgency.as_deref(),
        query.date.as_deref(),
        query.limit.unwrap_or(100),
    )
    .await?;

    let search = query.q.as_deref().map(|s| s.trim().to_ascii_lowercase());
    let assignee_filter = query
        .assignee
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase());
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let hydrated = hydrate_case(&state, row, false, false).await?;
        if let Some(q) = search.as_deref().filter(|s| !s.is_empty()) {
            let hit = hydrated.case_id.to_ascii_lowercase().contains(q)
                || hydrated.patient_name.to_ascii_lowercase().contains(q)
                || hydrated.policy_number.to_ascii_lowercase().contains(q)
                || hydrated
                    .insurer_name
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(q);
            if !hit {
                continue;
            }
        }
        if let Some(a) = assignee_filter.as_deref().filter(|s| !s.is_empty()) {
            let hit = hydrated
                .assignee_name
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(a);
            if !hit {
                continue;
            }
        }
        items.push(hydrated);
    }

    Ok(Json(items))
}

async fn get_case(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
) -> AppResult<Json<VerificationCase>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::Auditor,
        UserRole::OncallOfficer,
        UserRole::Patient,
    ])?;

    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    ensure_patient_owns_case(&user, &row)?;
    let mask_sensitive = user.role == UserRole::Patient;
    let hydrated = hydrate_case(&state, &row, true, mask_sensitive).await?;
    Ok(Json(hydrated))
}

fn ensure_patient_owns_case(user: &AuthenticatedUser, row: &CaseRow) -> AppResult<()> {
    if user.role == UserRole::Patient && !user.is_dev {
        let allowed_sub = row.created_by_subject.as_deref() == Some(user.subject.as_str())
            || user.subject == row.patient_id.to_string();
        if !allowed_sub {
            return Err(AppError::forbidden(
                "You can only access your own verification case.",
            ));
        }
    }
    Ok(())
}

async fn record_consent(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
    req_id: Option<Extension<RequestId>>,
    Json(req): Json<RecordConsentRequest>,
) -> AppResult<Json<RecordConsentResponse>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::Patient,
    ])?;

    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    ensure_patient_owns_case(&user, &row)?;
    if !req.granted {
        let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
        append_audit_tx(
            &mut tx,
            AuditWrite {
                actor_type: ActorType::User,
                actor_id: &user.subject,
                action: "CONSENT_DECLINED",
                entity_type: Some("case"),
                entity_id: Some(case_id),
                purpose: Some(req.purpose.as_str()),
                consent_id: None,
                detail: json!({ "method": req.method.as_str() }),
            },
        )
        .await?;
        tx.commit().await.map_err(|_| AppError::internal())?;
        return Ok(Json(RecordConsentResponse {
            consent_id: String::new(),
            status: "DECLINED".to_string(),
        }));
    }

    let consent_id = Uuid::now_v7();
    let evidence_raw = format!(
        "{}:{}:{}:{}",
        case_id,
        req.purpose.as_str(),
        req.method.as_str(),
        Utc::now().to_rfc3339()
    );
    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO consents (
            id, case_id, patient_id, purpose, method, evidence_hash,
            captured_by_subject, granted_at, expires_at
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,now(),now() + interval '7 days')
        "#,
    )
    .bind(consent_id)
    .bind(case_id)
    .bind(row.patient_id)
    .bind(req.purpose.as_str())
    .bind(req.method.as_str())
    .bind(sha256_bytes(evidence_raw.as_bytes()))
    .bind(&user.subject)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    let should_dispatch = row.state == "CONSENT_PENDING" || row.state == "CREATED";
    if should_dispatch {
        sqlx::query(
            "UPDATE verification_cases SET state = 'ELIGIBILITY_SENT', version = version + 1, updated_at = now() WHERE id = $1",
        )
        .bind(case_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
    }

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "CONSENT_GRANTED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some(req.purpose.as_str()),
            consent_id: Some(consent_id),
            detail: json!({ "method": req.method.as_str() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    insert_case_event(
        &state.db,
        case_id,
        CaseState::from_str(&row.state).ok(),
        if should_dispatch {
            CaseState::EligibilitySent
        } else {
            CaseState::ConsentOk
        },
        ActorType::User,
        Some(&user.subject),
        None,
        None,
        Some("GRANTED"),
        "Patient consent recorded.",
        json!({ "method": req.method.as_str(), "purpose": req.purpose.as_str() }),
    )
    .await;

    if should_dispatch {
        let trace_id = req_id
            .map(|Extension(r)| r.0)
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let state_bg = state.clone();
        let tenant = user.tenant_id;
        tokio::spawn(async move {
            run_eligibility_flow(
                state_bg,
                tenant,
                case_id,
                consent_id,
                trace_id,
                format!("elig:{case_id}:{consent_id}"),
            )
            .await;
        });
    }

    Ok(Json(RecordConsentResponse {
        consent_id: consent_id.to_string(),
        status: "GRANTED".to_string(),
    }))
}

async fn reverify_eligibility(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Path(case_id): Path<Uuid>,
    req_id: Option<Extension<RequestId>>,
) -> AppResult<(StatusCode, Json<ReverifyResponse>)> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
    ])?;

    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    let consent = fetch_latest_consent(&state.db, case_id)
        .await?
        .filter(|c| c.revoked_at.is_none())
        .ok_or_else(|| {
            AppError::consent_missing("Active patient consent is required before verification.")
        })?;
    let consent_uuid = Uuid::parse_str(&consent.id).map_err(|_| AppError::internal())?;

    let cur_state = CaseState::from_str(&row.state).unwrap_or(CaseState::Created);
    if !cur_state.can_transition_to(CaseState::EligibilitySent) {
        return Err(AppError::conflict(
            "Case is closed and cannot be re-verified.",
        ));
    }

    sqlx::query(
        "UPDATE verification_cases SET state = 'ELIGIBILITY_SENT', version = version + 1, updated_at = now() WHERE id = $1",
    )
    .bind(case_id)
    .execute(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let trace_id = req_id
        .map(|Extension(r)| r.0)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let idem = extract_idempotency_key(&headers)
        .unwrap_or_else(|| format!("reverify:{case_id}:{}", Uuid::now_v7()));
    let state_bg = state.clone();
    let tenant = user.tenant_id;
    tokio::spawn(async move {
        run_eligibility_flow(state_bg, tenant, case_id, consent_uuid, trace_id, idem).await;
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(ReverifyResponse {
            case_id: case_id.to_string(),
            status: CaseState::EligibilitySent,
            eta_seconds: 8,
        }),
    ))
}

async fn submit_preauth(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Path(case_id): Path<Uuid>,
    req_id: Option<Extension<RequestId>>,
    Json(req): Json<PreAuthSubmitRequest>,
) -> AppResult<Json<PreAuthResponse>> {
    user.require_roles(&[
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::AdmissionClerk,
    ])?;

    if req.procedure_codes.is_empty() || req.estimated_amount_minor <= 0 {
        return Err(AppError::bad_request(
            "Procedure codes and a positive estimated amount are required.",
        ));
    }

    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    let consent = fetch_latest_consent(&state.db, case_id)
        .await?
        .filter(|c| c.revoked_at.is_none())
        .ok_or_else(|| {
            AppError::consent_missing("Active patient consent is required for pre-authorization.")
        })?;
    let partner = resolve_partner(&state.db, &row.insurer_id.to_string()).await?;

    let elig_check_id: Option<Uuid> = req
        .eligibility_ref
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let doc_uuids: Vec<Uuid> = req
        .documents
        .iter()
        .filter_map(|s| Uuid::parse_str(s).ok())
        .collect();

    let diag_enc = state
        .cipher
        .encrypt_str(
            &serde_json::to_string(&req.diagnosis_codes).unwrap_or_else(|_| "[]".to_string()),
            "preauth:diagnosis",
        )
        .map_err(|_| AppError::internal())?;
    let summary_enc = state
        .cipher
        .encrypt_str(req.clinical_summary.trim(), "preauth:summary")
        .map_err(|_| AppError::internal())?;

    let preauth_req_id = Uuid::now_v7();
    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO preauth_requests (
            id, case_id, eligibility_check_id, procedure_codes, diagnosis_codes_enc,
            estimated_amount_minor, expected_stay_days, treating_doctor_reg_no,
            clinical_summary_enc, document_ids, emergency_flag, status
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,'SENT')
        "#,
    )
    .bind(preauth_req_id)
    .bind(case_id)
    .bind(elig_check_id)
    .bind(&req.procedure_codes)
    .bind(diag_enc)
    .bind(req.estimated_amount_minor)
    .bind(req.expected_stay_days.max(1) as i32)
    .bind(req.treating_doctor_reg_no.trim())
    .bind(summary_enc)
    .bind(&doc_uuids)
    .bind(req.emergency_flag)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    sqlx::query(
        "UPDATE verification_cases SET state = 'PREAUTH_SENT', version = version + 1, updated_at = now() WHERE id = $1 AND state <> 'CLOSED'",
    )
    .bind(case_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "PREAUTH_SUBMITTED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("PREAUTH"),
            consent_id: Uuid::parse_str(&consent.id).ok(),
            detail: json!({
                "preauth_request_id": preauth_req_id,
                "estimated_amount_minor": req.estimated_amount_minor,
                "procedure_codes": req.procedure_codes
            }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    insert_case_event(
        &state.db,
        case_id,
        CaseState::from_str(&row.state).ok(),
        CaseState::PreauthSent,
        ActorType::User,
        Some(&user.subject),
        Some("OUT"),
        Some("PREAUTH_REQUEST"),
        Some("SENT"),
        "Pre-authorization request submitted to insurer agent.",
        json!({ "estimated_amount_minor": req.estimated_amount_minor }),
    )
    .await;

    let policy_number = state
        .cipher
        .decrypt_str(&row.policy_number_enc, "case:policy_number")
        .unwrap_or_default();
    let patient_name = state
        .cipher
        .decrypt_str(&row.full_name_enc, "patient:full_name")
        .unwrap_or_default();
    let a2a_req = A2aPreAuthRequest {
        case_id: case_id.to_string(),
        eligibility_ref: req.eligibility_ref.unwrap_or_default(),
        policy_number,
        patient_name,
        urgency: Urgency::from_str(&row.urgency).unwrap_or(Urgency::Planned),
        service_category: ServiceCategory::from_str(&row.service_category)
            .unwrap_or(ServiceCategory::Inpatient),
        procedure_codes: req.procedure_codes,
        diagnosis_codes: req.diagnosis_codes,
        estimated_amount_minor: req.estimated_amount_minor,
        expected_stay_days: req.expected_stay_days.max(1),
        treating_doctor_reg_no: req.treating_doctor_reg_no,
        clinical_summary: req.clinical_summary,
        documents: Vec::new(),
        emergency_flag: req.emergency_flag,
    };

    let trace_id = req_id
        .map(|Extension(r)| r.0)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let idem = extract_idempotency_key(&headers)
        .unwrap_or_else(|| format!("preauth:{preauth_req_id}"));

    let (resp_env, _) = send_to_insurer(
        &state,
        &partner,
        case_id,
        &idem,
        MessageType::PreauthRequest,
        &consent.id,
        &trace_id,
        30_000,
        &a2a_req,
    )
    .await?;

    let mut preauth_resp: PreAuthResponse = serde_json::from_slice(&resp_env.payload)
        .map_err(|_| AppError::upstream("Invalid PreAuthResponse from insurer agent."))?;
    preauth_resp.estimated_amount_minor = Some(req.estimated_amount_minor);
    preauth_resp.decided_at = Some(Utc::now());

    persist_preauth_decision(
        &state,
        case_id,
        preauth_req_id,
        &partner.agent_id,
        &preauth_resp,
    )
    .await?;

    Ok(Json(preauth_resp))
}

async fn upload_document(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<DocumentRef>)> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
    ])?;

    let _ = fetch_case_row(&state.db, user.tenant_id, case_id).await?;

    let mut kind = DocumentKind::Other;
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut declared_mime = String::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::bad_request("Malformed multipart upload."))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "kind" {
            if let Ok(txt) = field.text().await {
                if let Ok(parsed) = DocumentKind::from_str(&txt) {
                    kind = parsed;
                }
            }
        } else if name == "file" {
            declared_mime = field.content_type().unwrap_or("").to_string();
            let bytes = field
                .bytes()
                .await
                .map_err(|_| AppError::bad_request("Failed to read uploaded file."))?;
            file_bytes = Some(bytes.to_vec());
        }
    }

    let data = file_bytes.ok_or_else(|| AppError::bad_request("Missing 'file' field."))?;
    let canonical_mime = validate_upload(&declared_mime, &data)?;
    let digest = sha256_bytes(&data);
    let object_key = state.store.put_object(case_id, canonical_mime, &data).await?;

    let doc_id = Uuid::now_v7();
    let now = Utc::now();
    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    sqlx::query(
        r#"
        INSERT INTO case_documents (
            id, case_id, kind, object_key, mime_type, size_bytes, sha256, uploaded_by_subject, uploaded_at
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
        "#,
    )
    .bind(doc_id)
    .bind(case_id)
    .bind(kind.as_str())
    .bind(&object_key)
    .bind(canonical_mime)
    .bind(data.len() as i64)
    .bind(digest)
    .bind(&user.subject)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "DOCUMENT_UPLOADED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("CASE_DOCUMENTATION"),
            consent_id: None,
            detail: json!({ "document_id": doc_id, "kind": kind.as_str(), "size_bytes": data.len() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok((
        StatusCode::CREATED,
        Json(DocumentRef {
            id: doc_id.to_string(),
            kind,
            file_name: Some(format!("{}.{}", kind.as_str().to_ascii_lowercase(), doc_id)),
            mime_type: canonical_mime.to_string(),
            size_bytes: data.len() as i64,
            extraction_confidence: None,
            uploaded_by: Some(user.subject),
            uploaded_at: now,
        }),
    ))
}

async fn emergency_override(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
    Json(req): Json<EmergencyOverrideRequest>,
) -> AppResult<Json<EmergencyOverrideResponse>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::OncallOfficer,
    ])?;

    let reason = req.reason.trim();
    if reason.len() < 3 || reason.len() > 1000 {
        return Err(AppError::bad_request(
            "An audit reason (3 to 1000 characters) is required for emergency override.",
        ));
    }

    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    let now = Utc::now();
    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    sqlx::query(
        r#"
        UPDATE verification_cases
        SET outcome = 'EMERGENCY_OVERRIDE',
            override_reason = $2,
            override_by = $3,
            override_at = $4,
            version = version + 1,
            updated_at = $4
        WHERE id = $1
        "#,
    )
    .bind(case_id)
    .bind(reason)
    .bind(&user.subject)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "EMERGENCY_OVERRIDE",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("PATIENT_SAFETY_OVERRIDE"),
            consent_id: None,
            detail: json!({ "reason": reason, "role": user.role.as_str() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    let cur_state = CaseState::from_str(&row.state).unwrap_or(CaseState::Escalated);
    insert_case_event(
        &state.db,
        case_id,
        Some(cur_state),
        cur_state,
        ActorType::User,
        Some(&user.subject),
        None,
        None,
        Some("EMERGENCY_OVERRIDE"),
        &format!("Emergency override logged by {}.", user.full_name),
        json!({ "reason": reason }),
    )
    .await;

    state
        .events
        .emit_case_event(
            "case.override_logged",
            &case_id.to_string(),
            Some(json!({ "outcome": "EMERGENCY_OVERRIDE" })),
        )
        .await;

    Ok(Json(EmergencyOverrideResponse {
        case_id: case_id.to_string(),
        outcome: CaseOutcome::EmergencyOverride,
        logged_at: now,
    }))
}

async fn resolve_escalation(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path((case_id, escalation_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<ResolveEscalationRequest>,
) -> AppResult<Json<ResolveEscalationResponse>> {
    user.require_roles(&[
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::OncallOfficer,
    ])?;

    let _ = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    let action = req.action.trim().to_ascii_uppercase();
    let new_status = match action.as_str() {
        "RESOLVE" => EscalationStatus::Resolved,
        "REASSIGN" | "REQUEST_INFO" => EscalationStatus::Acknowledged,
        _ => {
            return Err(AppError::bad_request(
                "Action must be RESOLVE, REASSIGN, or REQUEST_INFO.",
            ));
        }
    };

    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    let affected = sqlx::query(
        r#"
        UPDATE escalations
        SET status = $3,
            resolution = $4,
            assignee_name = COALESCE($5, assignee_name),
            resolved_by_subject = CASE WHEN $3 = 'RESOLVED' THEN $6 ELSE resolved_by_subject END,
            resolved_at = CASE WHEN $3 = 'RESOLVED' THEN now() ELSE resolved_at END
        WHERE id = $1 AND case_id = $2
        "#,
    )
    .bind(escalation_id)
    .bind(case_id)
    .bind(new_status.as_str())
    .bind(req.resolution.trim())
    .bind(req.assignee_id.as_deref().filter(|s| !s.trim().is_empty()))
    .bind(&user.subject)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?
    .rows_affected();

    if affected == 0 {
        return Err(AppError::not_found("Escalation not found for this case."));
    }

    if new_status == EscalationStatus::Resolved {
        sqlx::query(
            "UPDATE verification_cases SET state = 'RESOLVED', version = version + 1, updated_at = now() WHERE id = $1 AND state = 'ESCALATED'",
        )
        .bind(case_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
    }

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "ESCALATION_UPDATED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("EXCEPTION_HANDLING"),
            consent_id: None,
            detail: json!({ "escalation_id": escalation_id, "action": action, "status": new_status.as_str() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    if new_status == EscalationStatus::Resolved {
        state
            .events
            .publish_durable(
                "escalation.resolved",
                &json!({ "escalation_id": escalation_id, "case_id": case_id }),
            )
            .await;
    }

    Ok(Json(ResolveEscalationResponse {
        id: escalation_id.to_string(),
        status: new_status,
    }))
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

async fn get_case_audit(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
) -> AppResult<Json<Vec<AuditEntry>>> {
    user.require_roles(&[UserRole::Auditor, UserRole::HospitalAdmin])?;
    let _ = fetch_case_row(&state.db, user.tenant_id, case_id).await?;

    let rows = sqlx::query_as::<_, AuditRow>(
        r#"
        SELECT seq, id, occurred_at, actor_type, actor_id, action,
               entity_type, entity_id, purpose, consent_id, detail, entry_hash
        FROM audit_log
        WHERE entity_id = $1
        ORDER BY seq DESC
        LIMIT 250
        "#,
    )
    .bind(case_id)
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let items = rows
        .into_iter()
        .map(|r| AuditEntry {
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
            hospital_name: None,
            patient_ref: None,
            description: None,
            detail: Some(r.detail),
            entry_hash: Some(hex::encode(r.entry_hash)),
        })
        .collect();
    Ok(Json(items))
}

async fn scan_policy_card(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    mut multipart: Multipart,
) -> AppResult<Json<PolicyCardScanResponse>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
    ])?;

    let mut file_bytes: Option<Vec<u8>> = None;
    let mut declared_mime = String::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::bad_request("Malformed multipart upload."))?
    {
        if field.name() == Some("file") {
            declared_mime = field.content_type().unwrap_or("").to_string();
            file_bytes = Some(
                field
                    .bytes()
                    .await
                    .map_err(|_| AppError::bad_request("Failed to read uploaded card image."))?
                    .to_vec(),
            );
        }
    }

    let data = file_bytes.ok_or_else(|| AppError::bad_request("Missing 'file' field."))?;
    let mime = validate_upload(&declared_mime, &data)?;
    let extracted = state.ocr.extract_policy_card(&data, mime).await?;
    Ok(Json(extracted))
}

async fn list_insurers(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<InsurerPartner>>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::Auditor,
        UserRole::OncallOfficer,
    ])?;
    Ok(Json(list_partners(&state.db).await?))
}

#[derive(Debug, FromRow)]
struct DashCountsRow {
    total_today: i64,
    verifying_count: i64,
    needs_attention_count: i64,
    approved_count: i64,
    closed_today_count: i64,
    auto_resolved: i64,
    decided_total: i64,
}

#[derive(Debug, FromRow)]
struct LatencyRow {
    median_ms: Option<f64>,
    avg_ms: Option<f64>,
}

#[derive(Debug, FromRow)]
struct ReasonRow {
    reason: String,
    count: i64,
}

#[derive(Debug, FromRow)]
struct PartnerLatencyRow {
    insurer: String,
    median_ms: Option<f64>,
    p95_ms: Option<f64>,
}

async fn get_dashboard_summary(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<HospitalDashboardSummary>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::Auditor,
        UserRole::OncallOfficer,
    ])?;

    let counts = sqlx::query_as::<_, DashCountsRow>(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE created_at >= date_trunc('day', now())) AS total_today,
            COUNT(*) FILTER (WHERE state IN ('CREATED','CONSENT_PENDING','CONSENT_OK','ELIGIBILITY_SENT','PREAUTH_SENT')) AS verifying_count,
            COUNT(*) FILTER (WHERE state = 'ESCALATED' OR outcome = 'UNRESOLVED') AS needs_attention_count,
            COUNT(*) FILTER (WHERE outcome IN ('ELIGIBLE','PARTIAL') OR state = 'PREAUTH_DECIDED') AS approved_count,
            COUNT(*) FILTER (WHERE state = 'CLOSED' AND closed_at >= date_trunc('day', now())) AS closed_today_count,
            COUNT(*) FILTER (WHERE outcome = 'ELIGIBLE' AND state NOT IN ('ESCALATED','FAILED')) AS auto_resolved,
            COUNT(*) FILTER (WHERE outcome IS NOT NULL) AS decided_total
        FROM verification_cases
        WHERE hospital_id = $1
        "#,
    )
    .bind(user.tenant_id)
    .fetch_one(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let latency = sqlx::query_as::<_, LatencyRow>(
        r#"
        SELECT
            percentile_cont(0.5) WITHIN GROUP (ORDER BY ec.latency_ms)::float8 AS median_ms,
            AVG(ec.latency_ms)::float8 AS avg_ms
        FROM eligibility_checks ec
        JOIN verification_cases c ON c.id = ec.case_id
        WHERE c.hospital_id = $1 AND ec.latency_ms IS NOT NULL
        "#,
    )
    .bind(user.tenant_id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(LatencyRow {
        median_ms: None,
        avg_ms: None,
    });

    let open_escalations: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM escalations e
        JOIN verification_cases c ON c.id = e.case_id
        WHERE c.hospital_id = $1 AND e.status IN ('OPEN','ACKNOWLEDGED')
        "#,
    )
    .bind(user.tenant_id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);

    let (insurers_online, insurers_total): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE health_status = 'UP' AND is_active), COUNT(*) FILTER (WHERE is_active) FROM insurer_partners",
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or((0, 0));

    let reasons = sqlx::query_as::<_, ReasonRow>(
        r#"
        SELECT e.reason_code AS reason, COUNT(*) AS count
        FROM escalations e
        JOIN verification_cases c ON c.id = e.case_id
        WHERE c.hospital_id = $1
        GROUP BY e.reason_code
        ORDER BY count DESC
        LIMIT 8
        "#,
    )
    .bind(user.tenant_id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let partner_latencies = sqlx::query_as::<_, PartnerLatencyRow>(
        r#"
        SELECT ip.name AS insurer,
               percentile_cont(0.5) WITHIN GROUP (ORDER BY ec.latency_ms)::float8 AS median_ms,
               percentile_cont(0.95) WITHIN GROUP (ORDER BY ec.latency_ms)::float8 AS p95_ms
        FROM eligibility_checks ec
        JOIN verification_cases c ON c.id = ec.case_id
        JOIN insurer_partners ip ON ip.id = c.insurer_id
        WHERE c.hospital_id = $1 AND ec.latency_ms IS NOT NULL
        GROUP BY ip.name
        "#,
    )
    .bind(user.tenant_id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let auto_rate = if counts.decided_total > 0 {
        Some(((counts.auto_resolved as f64 / counts.decided_total as f64) * 1000.0).round() / 10.0)
    } else {
        None
    };

    Ok(Json(HospitalDashboardSummary {
        median_verification_seconds: latency.median_ms.map(|m| (m / 100.0).round() / 10.0),
        avg_verification_seconds: latency.avg_ms.map(|m| (m / 100.0).round() / 10.0),
        auto_resolve_rate_percent: auto_rate,
        total_cases_today: counts.total_today,
        verifying_count: counts.verifying_count,
        needs_attention_count: counts.needs_attention_count,
        approved_count: counts.approved_count,
        closed_today_count: counts.closed_today_count,
        open_escalations_count: open_escalations,
        insurers_online,
        insurers_total,
        escalations_by_reason: reasons
            .into_iter()
            .map(|r| ReasonCount {
                reason: r.reason,
                count: r.count,
            })
            .collect(),
        insurer_response_times: partner_latencies
            .into_iter()
            .map(|p| InsurerResponseTime {
                insurer: p.insurer,
                median_seconds: (p.median_ms.unwrap_or(0.0) / 100.0).round() / 10.0,
                p95_seconds: p.p95_ms.map(|v| (v / 100.0).round() / 10.0),
            })
            .collect(),
        volume_by_shift: Vec::new(),
        rejection_trends: Vec::new(),
    }))
}

async fn get_escalation_policy(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<EscalationPolicyPayload>> {
    user.require_roles(&[UserRole::HospitalAdmin, UserRole::Auditor])?;
    let rules = load_escalation_policy(&state.db).await;
    Ok(Json(EscalationPolicyPayload { rules }))
}

async fn update_escalation_policy(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(payload): Json<EscalationPolicyPayload>,
) -> AppResult<Json<EscalationPolicyPayload>> {
    user.require_roles(&[UserRole::HospitalAdmin])?;
    let val = serde_json::to_value(&payload.rules).map_err(|_| AppError::bad_request("Bad rules"))?;
    let mut tx = state.db.begin().await.map_err(|_| AppError::internal())?;
    sqlx::query(
        r#"
        INSERT INTO settings (key, value, updated_by, updated_at)
        VALUES ('escalation_policy', $1, $2, now())
        ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()
        "#,
    )
    .bind(val)
    .bind(&user.subject)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "ESCALATION_POLICY_UPDATED",
            entity_type: Some("settings"),
            entity_id: None,
            purpose: Some("ADMIN_CONFIG"),
            consent_id: None,
            detail: json!({ "rules_count": payload.rules.len() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok(Json(payload))
}

#[derive(Debug, FromRow)]
struct RosterRow {
    id: Uuid,
    name: String,
    role: String,
    timezone: String,
    quiet_hours: Option<Value>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct RosterMemberRow {
    id: Uuid,
    roster_id: Uuid,
    user_id: String,
    full_name: Option<String>,
    priority: i32,
    shift_start: String,
    shift_end: String,
    channels: Vec<String>,
    backup_contact: Option<String>,
}

async fn list_oncall_rosters(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<OncallRoster>>> {
    user.require_roles(&[
        UserRole::HospitalAdmin,
        UserRole::BillingExec,
        UserRole::OncallOfficer,
        UserRole::Auditor,
    ])?;

    let rosters = sqlx::query_as::<_, RosterRow>(
        "SELECT id, name, role, timezone, quiet_hours, created_at FROM oncall_rosters WHERE hospital_id = $1 ORDER BY created_at DESC",
    )
    .bind(user.tenant_id)
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let members = sqlx::query_as::<_, RosterMemberRow>(
        r#"
        SELECT m.id, m.roster_id, m.user_id, m.full_name, m.priority,
               m.shift_start, m.shift_end, m.channels, m.backup_contact
        FROM roster_members m
        JOIN oncall_rosters r ON r.id = m.roster_id
        WHERE r.hospital_id = $1
        ORDER BY m.priority ASC
        "#,
    )
    .bind(user.tenant_id)
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let items = rosters
        .into_iter()
        .map(|r| {
            let r_members = members
                .iter()
                .filter(|m| m.roster_id == r.id)
                .map(|m| RosterMember {
                    id: Some(m.id.to_string()),
                    user_id: m.user_id.clone(),
                    full_name: m.full_name.clone(),
                    priority: m.priority,
                    shift_start: m.shift_start.clone(),
                    shift_end: m.shift_end.clone(),
                    channels: m
                        .channels
                        .iter()
                        .filter_map(|c| NotificationChannel::from_str(c).ok())
                        .collect(),
                    backup_contact: m.backup_contact.clone(),
                })
                .collect();
            OncallRoster {
                id: r.id.to_string(),
                name: r.name,
                role: r.role,
                timezone: r.timezone,
                quiet_hours: r
                    .quiet_hours
                    .and_then(|v| serde_json::from_value(v).ok()),
                members: r_members,
                created_at: Some(r.created_at),
            }
        })
        .collect();
    Ok(Json(items))
}

async fn save_oncall_roster(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(req): Json<SaveOncallRosterRequest>,
) -> AppResult<Json<OncallRoster>> {
    user.require_roles(&[UserRole::HospitalAdmin])?;
    if req.name.trim().is_empty() {
        return Err(AppError::bad_request("Roster name is required."));
    }
    let roster_id = req
        .id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or_else(Uuid::now_v7);
    let qh_val = req
        .quiet_hours
        .as_ref()
        .and_then(|q| serde_json::to_value(q).ok());

    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    let upserted = sqlx::query(
        r#"
        INSERT INTO oncall_rosters (id, hospital_id, name, role, timezone, quiet_hours)
        VALUES ($1,$2,$3,$4,$5,$6)
        ON CONFLICT (id) DO UPDATE
        SET name = EXCLUDED.name, role = EXCLUDED.role, timezone = EXCLUDED.timezone,
            quiet_hours = EXCLUDED.quiet_hours, updated_at = now()
        WHERE oncall_rosters.hospital_id = EXCLUDED.hospital_id
        "#,
    )
    .bind(roster_id)
    .bind(user.tenant_id)
    .bind(req.name.trim())
    .bind(req.role.trim())
    .bind(req.timezone.trim())
    .bind(qh_val)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?
    .rows_affected();

    if upserted == 0 {
        return Err(AppError::forbidden(
            "Cannot modify a roster belonging to another hospital.",
        ));
    }

    sqlx::query("DELETE FROM roster_members WHERE roster_id = $1")
        .bind(roster_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;

    let mut saved_members = Vec::with_capacity(req.members.len());
    for mut m in req.members {
        let mid = Uuid::now_v7();
        let ch: Vec<String> = m.channels.iter().map(|c| c.as_str().to_string()).collect();
        sqlx::query(
            r#"
            INSERT INTO roster_members (id, roster_id, user_id, full_name, priority, shift_start, shift_end, channels, backup_contact)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
            "#,
        )
        .bind(mid)
        .bind(roster_id)
        .bind(&m.user_id)
        .bind(&m.full_name)
        .bind(m.priority)
        .bind(&m.shift_start)
        .bind(&m.shift_end)
        .bind(&ch)
        .bind(&m.backup_contact)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::internal())?;
        m.id = Some(mid.to_string());
        saved_members.push(m);
    }

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "ROSTER_SAVED",
            entity_type: Some("roster"),
            entity_id: Some(roster_id),
            purpose: Some("ADMIN_CONFIG"),
            consent_id: None,
            detail: json!({ "member_count": saved_members.len() }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok(Json(OncallRoster {
        id: roster_id.to_string(),
        name: req.name,
        role: req.role,
        timezone: req.timezone,
        quiet_hours: req.quiet_hours,
        members: saved_members,
        created_at: Some(Utc::now()),
    }))
}

async fn reveal_field(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
    Json(req): Json<RevealFieldRequest>,
) -> AppResult<Json<RevealFieldResponse>> {
    user.require_roles(&[
        UserRole::AdmissionClerk,
        UserRole::BillingExec,
        UserRole::HospitalAdmin,
        UserRole::Auditor,
    ])?;
    let reason = req.reason.trim();
    if reason.len() < 3 {
        return Err(AppError::bad_request(
            "A reason is required to reveal a masked field.",
        ));
    }
    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    let value = match req.field.trim().to_ascii_lowercase().as_str() {
        "policy_number" => state
            .cipher
            .decrypt_str(&row.policy_number_enc, "case:policy_number")
            .ok(),
        "phone" => row
            .phone_enc
            .as_deref()
            .and_then(|b| state.cipher.decrypt_str(b, "patient:phone").ok()),
        "national_health_id" => row
            .national_health_id_enc
            .as_deref()
            .and_then(|b| state.cipher.decrypt_str(b, "patient:nhid").ok()),
        "date_of_birth" => state.cipher.decrypt_str(&row.dob_enc, "patient:dob").ok(),
        _ => None,
    };

    append_audit_pool(
        &state.db,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "PHI_REVEALED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some(reason),
            consent_id: None,
            detail: json!({ "field": req.field.trim(), "role": user.role.as_str() }),
        },
    )
    .await?;

    Ok(Json(RevealFieldResponse {
        logged: true,
        value,
    }))
}

async fn revoke_consent(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
    Json(req): Json<RevokeConsentRequest>,
) -> AppResult<Json<RevokeConsentResponse>> {
    user.require_roles(&[
        UserRole::Patient,
        UserRole::HospitalAdmin,
        UserRole::AdmissionClerk,
    ])?;
    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    ensure_patient_owns_case(&user, &row)?;
    let reason = req
        .reason
        .as_deref()
        .unwrap_or("Patient revoked consent")
        .trim()
        .to_string();
    let now = Utc::now();

    let mut tx = state.begin_tenant_tx(user.tenant_id).await?;
    sqlx::query(
        "UPDATE consents SET revoked_at = $2, revoke_reason = $3 WHERE case_id = $1 AND revoked_at IS NULL",
    )
    .bind(case_id)
    .bind(now)
    .bind(&reason)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::internal())?;

    append_audit_tx(
        &mut tx,
        AuditWrite {
            actor_type: ActorType::User,
            actor_id: &user.subject,
            action: "CONSENT_REVOKED",
            entity_type: Some("case"),
            entity_id: Some(case_id),
            purpose: Some("BENEFICIARY_PRIVACY"),
            consent_id: None,
            detail: json!({ "reason": reason }),
        },
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::internal())?;

    Ok(Json(RevokeConsentResponse { revoked_at: now }))
}

async fn get_access_history(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Path(case_id): Path<Uuid>,
) -> AppResult<Json<Vec<PatientAccessEntry>>> {
    user.require_roles(&[
        UserRole::Patient,
        UserRole::Auditor,
        UserRole::HospitalAdmin,
    ])?;
    let row = fetch_case_row(&state.db, user.tenant_id, case_id).await?;
    ensure_patient_owns_case(&user, &row)?;

    let rows = sqlx::query_as::<_, AuditRow>(
        r#"
        SELECT seq, id, occurred_at, actor_type, actor_id, action,
               entity_type, entity_id, purpose, consent_id, detail, entry_hash
        FROM audit_log
        WHERE entity_id = $1
          AND action IN ('CASE_CREATED','CONSENT_GRANTED','CONSENT_REVOKED','ELIGIBILITY_RETURNED','PREAUTH_SUBMITTED','PREAUTH_DECIDED','PHI_REVEALED')
        ORDER BY seq DESC
        LIMIT 100
        "#,
    )
    .bind(case_id)
    .fetch_all(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    let entries = rows
        .into_iter()
        .map(|r| PatientAccessEntry {
            id: r.id.to_string(),
            accessed_at: r.occurred_at,
            organization: if r.actor_type == "INSURER_AGENT" {
                "Insurance Partner".to_string()
            } else {
                "Hospital Care Team".to_string()
            },
            actor_role: r.actor_type,
            purpose: r.purpose.unwrap_or(r.action),
            consent_id: r.consent_id.map(|u| u.to_string()),
        })
        .collect();
    Ok(Json(entries))
}

#[derive(Debug, Deserialize)]
struct WsQuery {
    case: Option<String>,
    token: Option<String>,
}

async fn ws_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> AppResult<Response> {
    if state.auth.mode() == AuthMode::Oidc {
        let header_tok = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer ").or_else(|| s.strip_prefix("bearer ")))
            .map(str::trim);
        let tok = header_tok
            .or_else(|| query.token.as_deref().map(str::trim))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::unauthorized("Missing token for WebSocket connection."))?;
        let ws_user = state.auth.verify_oidc_jwt(tok).await?;
        if ws_user.role == UserRole::Patient {
            let cid = query
                .case
                .as_deref()
                .and_then(|s| Uuid::parse_str(s.trim()).ok())
                .ok_or_else(|| {
                    AppError::forbidden("Patients must specify their own case ID for live updates.")
                })?;
            let row = fetch_case_row(&state.db, ws_user.tenant_id, cid).await?;
            ensure_patient_owns_case(&ws_user, &row)?;
        }
    }

    Ok(ws.on_upgrade(move |socket| handle_ws_socket(socket, state, query.case)))
}

async fn handle_ws_socket(mut socket: WebSocket, state: AppState, case_filter: Option<String>) {
    let mut rx = state.events.subscribe_ws();
    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(25));
    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if socket.send(Message::Ping(Bytes::from_static(b"ping"))).await.is_err() {
                    break;
                }
            }
            msg = rx.recv() => {
                match msg {
                    Ok(ev) => {
                        if let Some(filter) = case_filter.as_deref().filter(|s| !s.is_empty()) {
                            if ev.case_id != filter {
                                continue;
                            }
                        }
                        if let Ok(text) = serde_json::to_string(&ev) {
                            if socket.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Ping(p))) => {
                        let _ = socket.send(Message::Pong(p)).await;
                    }
                    _ => {}
                }
            }
        }
    }
}
