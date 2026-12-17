use crate::engine::{authenticate_hospital_envelope, process_eligibility, process_preauth};
use crate::state::AppState;
use carelink_core::{build_signed_envelope, validate_envelope_metadata};
use carelink_crypto::envelope_sha256;
use carelink_proto::{Envelope, InsuranceAgent, MessageType, CURRENT_SCHEMA_VERSION};
use carelink_types::*;
use chrono::{DateTime, Utc};
use sqlx::FromRow;
use std::str::FromStr;
use tonic::{Request, Response, Status};
use uuid::Uuid;

#[derive(Clone)]
pub struct InsuranceGrpcService {
    pub state: AppState,
}

#[tonic::async_trait]
impl InsuranceAgent for InsuranceGrpcService {
    async fn check_eligibility(
        &self,
        request: Request<Envelope>,
    ) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner(), Some(MessageType::EligibilityRequest))
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }

    async fn request_pre_auth(
        &self,
        request: Request<Envelope>,
    ) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner(), Some(MessageType::PreauthRequest))
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }

    async fn get_case_status(
        &self,
        request: Request<Envelope>,
    ) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner(), Some(MessageType::StatusQuery))
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }

    async fn submit_documents(
        &self,
        request: Request<Envelope>,
    ) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner(), Some(MessageType::DocumentBundle))
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }

    async fn ping(&self, request: Request<Envelope>) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner(), Some(MessageType::Ping))
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }
}

#[derive(Debug, FromRow)]
struct LatestPreAuthDecisionRow {
    preauth_case_id: Uuid,
    decision: String,
    approved_amount_minor: Option<i64>,
    conditions: serde_json::Value,
    reason_codes: Vec<String>,
    decision_source: String,
    reviewer_subject: Option<String>,
    valid_from: Option<DateTime<Utc>>,
    valid_to: Option<DateTime<Utc>>,
    decided_at: DateTime<Utc>,
    remarks: Option<String>,
}

/// Shared handler for both Tonic gRPC (`InsuranceAgent`) and `POST /a2a/v1/envelope` JSON fallback.
/// Enforces all 6 message handling rules from Backend Schema Section 2.3.
pub async fn handle_inbound_envelope(
    state: &AppState,
    env: Envelope,
    expected_type: Option<MessageType>,
) -> AppResult<Envelope> {
    let raw_type = MessageType::try_from(env.r#type).unwrap_or(MessageType::Unspecified);
    let requires_consent = matches!(
        raw_type,
        MessageType::EligibilityRequest
            | MessageType::PreauthRequest
            | MessageType::DocumentBundle
    );

    let mt = validate_envelope_metadata(
        &env,
        &state.config.agent_id,
        state.config.clock_skew_ms,
        requires_consent,
    )?;

    if let Some(exp) = expected_type {
        if mt != exp {
            return Err(AppError::bad_request(
                "A2A envelope message type does not match the called RPC.",
            ));
        }
    }

    // Rule 1: authenticate hospital registry & verify Ed25519 signature over canonical envelope.
    let hospital = authenticate_hospital_envelope(state, &env).await?;

    // Rules 3 & 4: replay protection on `message_id` and deduplication on `(sender_id, idempotency_key)`.
    let msg_id = Uuid::parse_str(&env.message_id)
        .map_err(|_| AppError::bad_request("Invalid A2A message_id UUID."))?;
    let corr_id = Uuid::parse_str(&env.correlation_id).unwrap_or(msg_id);

    let replay: Option<Option<Vec<u8>>> = sqlx::query_scalar(
        r#"
        SELECT response_enc
        FROM a2a_messages
        WHERE direction = 'IN'
          AND (id = $1 OR (peer_id = $2 AND idempotency_key = $3))
        LIMIT 1
        "#,
    )
    .bind(msg_id)
    .bind(&env.sender_id)
    .bind(&env.idempotency_key)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;

    if let Some(resp_opt) = replay {
        if let Some(resp_enc) = resp_opt {
            if let Ok(raw) = state.cipher.decrypt_bytes(&resp_enc, "a2a:response") {
                if let Ok(json_env) = serde_json::from_slice::<JsonEnvelope>(&raw) {
                    return Envelope::try_from(json_env);
                }
            }
        }
        return Err(AppError::new(
            ErrorCode::MsgReplay,
            "Duplicate message_id or idempotency_key already processed.",
        ));
    }

    // Per-hospital rate limiting via Redis.
    let allowed = state
        .cache
        .allow_rate(&format!("rl:a2a:{}", hospital.agent_id), 600, 60)
        .await;
    if !allowed {
        return Err(AppError::rate_limited(1_000));
    }

    // Persist inbound envelope BEFORE domain inserts so FK `incoming_requests.message_id` succeeds.
    let payload_enc = state
        .cipher
        .encrypt_bytes(&env.payload, "a2a:payload")
        .map_err(|_| AppError::internal())?;
    let created_at =
        DateTime::<Utc>::from_timestamp_millis(env.created_at_ms).unwrap_or_else(Utc::now);
    let expires_at =
        DateTime::<Utc>::from_timestamp_millis(env.expires_at_ms).unwrap_or_else(Utc::now);

    sqlx::query(
        r#"
        INSERT INTO a2a_messages (
            id, correlation_id, direction, peer_id, type, idempotency_key,
            schema_version, envelope_hash, payload_enc, signature,
            status, attempts, created_at, expires_at
        )
        VALUES ($1,$2,'IN',$3,$4,$5,$6,$7,$8,$9,'DELIVERED',1,$10,$11)
        "#,
    )
    .bind(msg_id)
    .bind(corr_id)
    .bind(&env.sender_id)
    .bind(message_type_to_str(env.r#type))
    .bind(&env.idempotency_key)
    .bind(&env.schema_version)
    .bind(envelope_sha256(&env))
    .bind(payload_enc)
    .bind(&env.signature)
    .bind(created_at)
    .bind(expires_at)
    .execute(&state.db)
    .await
    .map_err(|e| {
        if e.as_database_error()
            .is_some_and(|db_err| db_err.is_unique_violation())
        {
            AppError::new(ErrorCode::MsgReplay, "Duplicate A2A message.")
        } else {
            tracing::error!(error = %e, "failed to store inbound a2a_message");
            AppError::internal()
        }
    })?;

    let (resp_type, resp_payload_json) = match mt {
        MessageType::EligibilityRequest => {
            let req: A2aEligibilityRequest = serde_json::from_slice(&env.payload)
                .map_err(|_| AppError::bad_request("Invalid EligibilityRequest payload."))?;
            let res = process_eligibility(state, &hospital, msg_id, &env.consent_ref, &req).await?;
            (
                MessageType::EligibilityResponse,
                serde_json::to_value(res).map_err(|_| AppError::internal())?,
            )
        }
        MessageType::PreauthRequest => {
            let req: A2aPreAuthRequest = serde_json::from_slice(&env.payload)
                .map_err(|_| AppError::bad_request("Invalid PreAuthRequest payload."))?;
            let res = process_preauth(state, &hospital, msg_id, &env.consent_ref, &req).await?;
            (
                MessageType::PreauthResponse,
                serde_json::to_value(res).map_err(|_| AppError::internal())?,
            )
        }
        MessageType::StatusQuery => {
            let query: A2aStatusQuery = serde_json::from_slice(&env.payload)
                .map_err(|_| AppError::bad_request("Invalid StatusQuery payload."))?;
            let latest = sqlx::query_as::<_, LatestPreAuthDecisionRow>(
                r#"
                SELECT pc.id AS preauth_case_id, pd.decision, pd.approved_amount_minor,
                       pd.conditions, pd.reason_codes, pd.decision_source,
                       pd.reviewer_subject, pd.valid_from, pd.valid_to, pd.decided_at, pd.remarks
                FROM preauth_cases pc
                JOIN preauth_decisions pd ON pd.preauth_case_id = pc.id
                WHERE pc.case_ref = $1 AND pc.hospital_id = $2
                ORDER BY pd.decided_at DESC
                LIMIT 1
                "#,
            )
            .bind(&query.case_id)
            .bind(hospital.id)
            .fetch_optional(&state.db)
            .await
            .map_err(|_| AppError::internal())?;

            let preauth = latest.map(|r| {
                let dec = PreAuthDecisionType::from_str(&r.decision)
                    .unwrap_or(PreAuthDecisionType::NeedsReview);
                PreAuthResponse {
                    case_id: query.case_id.clone(),
                    preauth_id: r.preauth_case_id.to_string(),
                    decision: dec,
                    approved_amount_minor: r.approved_amount_minor,
                    estimated_amount_minor: None,
                    currency: Some(DEFAULT_CURRENCY.to_string()),
                    valid_from: r.valid_from,
                    valid_to: r.valid_to,
                    conditions: serde_json::from_value(r.conditions).unwrap_or_default(),
                    reason_codes: r.reason_codes,
                    requested_documents: None,
                    decision_source: DecisionSource::from_str(&r.decision_source)
                        .unwrap_or(DecisionSource::AutoRules),
                    reviewer_ref: r.reviewer_subject,
                    next_action: match dec {
                        PreAuthDecisionType::Approved
                        | PreAuthDecisionType::PartiallyApproved => NextAction::Proceed,
                        PreAuthDecisionType::NeedsReview => NextAction::AwaitReview,
                        PreAuthDecisionType::Rejected => NextAction::PatientPays,
                    },
                    decided_at: Some(r.decided_at),
                    procedure_codes: None,
                    diagnosis_codes: None,
                    expected_stay_days: None,
                    treating_doctor_reg_no: None,
                    clinical_summary: None,
                }
            });
            let update = A2aStatusUpdate {
                case_id: query.case_id,
                preauth,
                eligibility: None,
                remarks: None,
                updated_at: Utc::now(),
            };
            (
                MessageType::StatusUpdate,
                serde_json::to_value(update).map_err(|_| AppError::internal())?,
            )
        }
        MessageType::DocumentBundle => {
            let bundle: A2aDocumentBundle = serde_json::from_slice(&env.payload)
                .map_err(|_| AppError::bad_request("Invalid DocumentBundle payload."))?;
            let docs_json = serde_json::to_value(&bundle.documents).unwrap_or_default();
            let _ = sqlx::query(
                "UPDATE preauth_cases SET documents = $1, updated_at = now() WHERE case_ref = $2 AND hospital_id = $3",
            )
            .bind(docs_json)
            .bind(&bundle.case_id)
            .bind(hospital.id)
            .execute(&state.db)
            .await;
            let ack = A2aAck {
                ack_message_id: env.message_id.clone(),
                status: "DOCUMENTS_RECORDED".to_string(),
                received_at: Utc::now(),
            };
            (
                MessageType::Ack,
                serde_json::to_value(ack).map_err(|_| AppError::internal())?,
            )
        }
        MessageType::Ping => {
            let pong = A2aPing {
                agent_id: state.config.agent_id.clone(),
                supported_versions: vec![CURRENT_SCHEMA_VERSION.to_string()],
                timestamp_utc: Utc::now(),
            };
            (
                MessageType::Ping,
                serde_json::to_value(pong).map_err(|_| AppError::internal())?,
            )
        }
        _ => {
            return Err(AppError::bad_request(
                "Unsupported inbound message type for InsuranceAgent.",
            ));
        }
    };

    let resp_env = build_signed_envelope(
        &state.signer,
        &state.config.agent_id,
        &env.sender_id,
        &env.correlation_id,
        &format!("resp:{}", env.message_id),
        resp_type,
        &env.consent_ref,
        &env.trace_id,
        30_000,
        &resp_payload_json,
    )?;

    if let Ok(resp_bytes) = serde_json::to_vec(&JsonEnvelope::from(&resp_env)) {
        if let Ok(resp_enc) = state.cipher.encrypt_bytes(&resp_bytes, "a2a:response") {
            let _ = sqlx::query(
                "UPDATE a2a_messages SET status = 'PROCESSED', response_enc = $2, processed_at = now() WHERE id = $1",
            )
            .bind(msg_id)
            .bind(resp_enc)
            .execute(&state.db)
            .await;
        }
    }

    let _ = sqlx::query(
        "UPDATE hospital_registry SET health_status = 'UP', updated_at = now() WHERE id = $1",
    )
    .bind(hospital.id)
    .execute(&state.db)
    .await;

    metrics::counter!("carelink_insurer_a2a_handled_total", "type" => message_type_to_str(mt as i32)).increment(1);
    Ok(resp_env)
}
