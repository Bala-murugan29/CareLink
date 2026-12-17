use crate::a2a_client::record_a2a_message;
use crate::orchestrator::persist_preauth_decision;
use crate::repo::{create_escalation, insert_case_event, resolve_partner};
use crate::state::AppState;
use carelink_core::{
    build_signed_envelope, validate_envelope_metadata, verify_envelope_signature,
};
use carelink_crypto::parse_verifying_key;
use carelink_proto::{Envelope, HospitalAgent, MessageType};
use carelink_types::*;
use chrono::Utc;
use serde_json::json;
use tonic::{Request, Response, Status};
use uuid::Uuid;

#[derive(Clone)]
pub struct HospitalGrpcService {
    pub state: AppState,
}

#[tonic::async_trait]
impl HospitalAgent for HospitalGrpcService {
    async fn push_status_update(
        &self,
        request: Request<Envelope>,
    ) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner())
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }

    async fn request_info(&self, request: Request<Envelope>) -> Result<Response<Envelope>, Status> {
        handle_inbound_envelope(&self.state, request.into_inner())
            .await
            .map(Response::new)
            .map_err(AppError::into_tonic_status)
    }
}

/// Shared handler for both Tonic gRPC (`HospitalAgent`) and `POST /a2a/v1/envelope` JSON fallback.
pub async fn handle_inbound_envelope(state: &AppState, env: Envelope) -> AppResult<Envelope> {
    let mt = validate_envelope_metadata(
        &env,
        &state.config.agent_id,
        state.config.clock_skew_ms,
        false,
    )?;

    let partner = resolve_partner(&state.db, &env.sender_id).await.map_err(|_| {
        AppError::new(
            ErrorCode::AuthUnknownSender,
            "Sender insurer agent is not registered.",
        )
    })?;

    if let Some(pem) = partner
        .public_key_pem
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        let vk = parse_verifying_key(pem).map_err(|_| {
            AppError::new(
                ErrorCode::AuthInvalidSignature,
                "Stored insurer public key is invalid.",
            )
        })?;
        verify_envelope_signature(&env, &vk)?;
    } else if state.config.app_env.is_production() {
        return Err(AppError::new(
            ErrorCode::AuthInvalidSignature,
            "Insurer signing key is not configured.",
        ));
    }

    // Replay check on message_id
    let msg_id = Uuid::parse_str(&env.message_id).map_err(|_| AppError::bad_request("Bad message_id"))?;
    let existing: Option<Option<Vec<u8>>> = sqlx::query_scalar(
        "SELECT response_enc FROM a2a_messages WHERE id = $1 AND direction = 'IN'",
    )
    .bind(msg_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|_| AppError::internal())?;
    if let Some(Some(resp_enc)) = existing {
        if let Ok(raw) = state.cipher.decrypt_bytes(&resp_enc, "a2a:response") {
            if let Ok(json_env) = serde_json::from_slice::<JsonEnvelope>(&raw) {
                return Envelope::try_from(json_env);
            }
        }
    }

    let corr_id = Uuid::parse_str(&env.correlation_id).unwrap_or(msg_id);
    let resp_payload = match mt {
        MessageType::StatusUpdate => {
            let update: A2aStatusUpdate = serde_json::from_slice(&env.payload)
                .map_err(|_| AppError::bad_request("Invalid StatusUpdate payload."))?;
            let case_id = Uuid::parse_str(&update.case_id)
                .map_err(|_| AppError::bad_request("Invalid case_id in StatusUpdate."))?;

            if let Some(preauth) = &update.preauth {
                let req_id: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM preauth_requests WHERE case_id = $1 ORDER BY sent_at DESC LIMIT 1",
                )
                .bind(case_id)
                .fetch_optional(&state.db)
                .await
                .map_err(|_| AppError::internal())?;
                if let Some(rid) = req_id {
                    persist_preauth_decision(state, case_id, rid, &partner.agent_id, preauth)
                        .await?;
                }
            } else {
                insert_case_event(
                    &state.db,
                    case_id,
                    None,
                    CaseState::EligibilityReceived,
                    ActorType::InsurerAgent,
                    Some(&partner.agent_id),
                    Some("IN"),
                    Some("STATUS_UPDATE"),
                    Some("RECEIVED"),
                    update
                        .remarks
                        .as_deref()
                        .unwrap_or("Received async status update from insurer."),
                    json!({}),
                )
                .await;
                state
                    .events
                    .emit_case_event("case.status_updated", &case_id.to_string(), None)
                    .await;
            }
            A2aAck {
                ack_message_id: env.message_id.clone(),
                status: "ACCEPTED".to_string(),
                received_at: Utc::now(),
            }
        }
        MessageType::InfoRequest => {
            let info: A2aInfoRequest = serde_json::from_slice(&env.payload)
                .map_err(|_| AppError::bad_request("Invalid InfoRequest payload."))?;
            let case_id = Uuid::parse_str(&info.case_id)
                .map_err(|_| AppError::bad_request("Invalid case_id in InfoRequest."))?;
            let _ = sqlx::query(
                "UPDATE verification_cases SET state = 'ESCALATED', version = version + 1, updated_at = now() WHERE id = $1 AND state <> 'CLOSED'",
            )
            .bind(case_id)
            .execute(&state.db)
            .await;

            let summary = format!(
                "Insurer requested additional information: {}. Documents: {}",
                info.remarks,
                info.requested_documents.join(", ")
            );
            insert_case_event(
                &state.db,
                case_id,
                None,
                CaseState::Escalated,
                ActorType::InsurerAgent,
                Some(&partner.agent_id),
                Some("IN"),
                Some("INFO_REQUEST"),
                Some("OPEN"),
                &summary,
                json!({ "requested_documents": info.requested_documents }),
            )
            .await;
            let _ = create_escalation(
                state,
                case_id,
                "INFO_REQUESTED",
                Severity::Medium,
                &summary,
                vec!["Insurer claims officer requested supporting documents".into()],
                "Upload the requested documents under the Documents tab and resubmit.",
                60,
            )
            .await;
            state
                .events
                .emit_case_event(
                    "case.info_requested",
                    &case_id.to_string(),
                    Some(json!({ "requested_documents": info.requested_documents })),
                )
                .await;
            A2aAck {
                ack_message_id: env.message_id.clone(),
                status: "ACCEPTED".to_string(),
                received_at: Utc::now(),
            }
        }
        MessageType::Ping => A2aAck {
            ack_message_id: env.message_id.clone(),
            status: "PONG".to_string(),
            received_at: Utc::now(),
        },
        _ => {
            return Err(AppError::bad_request(
                "HospitalAgent only accepts STATUS_UPDATE, INFO_REQUEST, or PING.",
            ));
        }
    };

    let ack_env = build_signed_envelope(
        &state.signer,
        &state.config.agent_id,
        &env.sender_id,
        &env.correlation_id,
        &format!("ack:{}", env.message_id),
        MessageType::Ack,
        &env.consent_ref,
        &env.trace_id,
        30_000,
        &resp_payload,
    )?;

    let resp_json_bytes = serde_json::to_vec(&JsonEnvelope::from(&ack_env)).ok();
    record_a2a_message(
        state,
        &env,
        msg_id,
        corr_id,
        "IN",
        "PROCESSED",
        resp_json_bytes.as_deref(),
    )
    .await;

    Ok(ack_env)
}
