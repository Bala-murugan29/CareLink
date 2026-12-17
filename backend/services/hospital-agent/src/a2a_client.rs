use crate::state::AppState;
use carelink_core::{
    build_signed_envelope, validate_envelope_metadata, validate_outbound_url,
    verify_envelope_signature, TransportMode,
};
use carelink_crypto::{envelope_sha256, parse_verifying_key};
use carelink_proto::{Envelope, InsuranceAgentClient, MessageType};
use carelink_types::{message_type_to_str, AppError, AppResult, ErrorCode, JsonEnvelope};
use chrono::{DateTime, Utc};
use std::time::{Duration, Instant};
use tonic::transport::Endpoint;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PartnerTarget {
    pub id: Uuid,
    pub agent_id: String,
    pub grpc_endpoint: String,
    pub http_endpoint: Option<String>,
    pub public_key_pem: Option<String>,
}

/// Sends a signed A2A envelope to an `InsuranceAgent` using configured transport (`grpc`, `http`, or `dual`)
/// with bounded exponential backoff retries, verifying the counterparty signature on response.
#[allow(clippy::too_many_arguments)]
pub async fn send_to_insurer<T: serde::Serialize>(
    state: &AppState,
    partner: &PartnerTarget,
    correlation_id: Uuid,
    idempotency_key: &str,
    msg_type: MessageType,
    consent_ref: &str,
    trace_id: &str,
    ttl_ms: i64,
    payload: &T,
) -> AppResult<(Envelope, i32)> {
    let env = build_signed_envelope(
        &state.signer,
        &state.config.agent_id,
        &partner.agent_id,
        &correlation_id.to_string(),
        idempotency_key,
        msg_type,
        consent_ref,
        trace_id,
        ttl_ms,
        payload,
    )?;

    let msg_uuid = Uuid::parse_str(&env.message_id).unwrap_or_else(|_| Uuid::now_v7());
    record_a2a_message(state, &env, msg_uuid, correlation_id, "OUT", "SENT", None).await;
    state
        .events
        .publish_durable(
            &format!("a2a.out.{}", partner.agent_id),
            &JsonEnvelope::from(&env),
        )
        .await;

    let max_attempts: u32 = if ttl_ms >= 20_000 { 3 } else { 2 };
    let mut last_err = AppError::upstream("Insurer agent is currently unreachable.");
    let start = Instant::now();

    for attempt in 1..=max_attempts {
        match dispatch_once(state, partner, env.clone()).await {
            Ok(resp_env) => {
                let latency_ms = start.elapsed().as_millis().min(i32::MAX as u128) as i32;
                verify_partner_response(state, partner, &resp_env)?;

                let resp_uuid =
                    Uuid::parse_str(&resp_env.message_id).unwrap_or_else(|_| Uuid::now_v7());
                record_a2a_message(
                    state,
                    &resp_env,
                    resp_uuid,
                    correlation_id,
                    "IN",
                    "PROCESSED",
                    None,
                )
                .await;
                mark_outbound_status(state, msg_uuid, "PROCESSED", attempt as i32).await;
                update_partner_health(state, partner.id, "UP", Some(latency_ms)).await;
                metrics::counter!("carelink_a2a_sent_total", "outcome" => "ok").increment(1);
                return Ok((resp_env, latency_ms));
            }
            Err(err) => {
                let retryable = err.retryable;
                last_err = err;
                mark_outbound_status(state, msg_uuid, "FAILED", attempt as i32).await;
                if !retryable || attempt == max_attempts {
                    break;
                }
                let backoff_ms = 250u64.saturating_mul(1u64 << (attempt - 1));
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
            }
        }
    }

    update_partner_health(state, partner.id, "DOWN", None).await;
    metrics::counter!("carelink_a2a_sent_total", "outcome" => "error").increment(1);
    state
        .events
        .publish_durable("dlq.a2a", &JsonEnvelope::from(&env))
        .await;
    Err(last_err)
}

async fn dispatch_once(
    state: &AppState,
    partner: &PartnerTarget,
    env: Envelope,
) -> AppResult<Envelope> {
    match state.config.transport_mode {
        TransportMode::Grpc => send_grpc(state, partner, env).await,
        TransportMode::Http => send_http_json(state, partner, &env).await,
        TransportMode::Dual => match send_grpc(state, partner, env.clone()).await {
            Ok(resp) => Ok(resp),
            Err(grpc_err) if grpc_err.retryable && partner.http_endpoint.is_some() => {
                tracing::warn!(
                    partner = %partner.agent_id,
                    "gRPC A2A call unavailable; attempting signed HTTPS/JSON fallback"
                );
                send_http_json(state, partner, &env).await
            }
            Err(e) => Err(e),
        },
    }
}

async fn send_grpc(
    state: &AppState,
    partner: &PartnerTarget,
    env: Envelope,
) -> AppResult<Envelope> {
    validate_outbound_url(&partner.grpc_endpoint, state.config.app_env, true)
        .map_err(|_| AppError::upstream("Configured insurer gRPC endpoint is invalid."))?;

    let mut endpoint = Endpoint::from_shared(partner.grpc_endpoint.clone())
        .map_err(|_| AppError::upstream("Invalid insurer gRPC endpoint URI."))?
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(10));

    if let Some(tls) = state
        .config
        .mtls
        .client_tls_config()
        .map_err(|_| AppError::internal())?
    {
        endpoint = endpoint.tls_config(tls).map_err(|_| AppError::internal())?;
    }

    let channel = endpoint
        .connect()
        .await
        .map_err(|_| AppError::upstream("Could not connect to insurer gRPC agent."))?;
    let mut client = InsuranceAgentClient::new(channel);
    let mt = MessageType::try_from(env.r#type).unwrap_or(MessageType::Unspecified);
    let resp = match mt {
        MessageType::EligibilityRequest => client.check_eligibility(env).await,
        MessageType::PreauthRequest => client.request_pre_auth(env).await,
        MessageType::StatusQuery => client.get_case_status(env).await,
        MessageType::DocumentBundle => client.submit_documents(env).await,
        MessageType::Ping => client.ping(env).await,
        _ => return Err(AppError::bad_request("Unsupported outbound gRPC A2A message type.")),
    };

    match resp {
        Ok(r) => Ok(r.into_inner()),
        Err(status) => Err(map_tonic_error(status)),
    }
}

async fn send_http_json(
    state: &AppState,
    partner: &PartnerTarget,
    env: &Envelope,
) -> AppResult<Envelope> {
    let base = partner
        .http_endpoint
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::upstream("Insurer HTTP fallback endpoint is not configured."))?;
    let parsed = validate_outbound_url(base, state.config.app_env, true)
        .map_err(|_| AppError::upstream("Configured insurer HTTP endpoint is invalid."))?;
    let url = format!("{}/a2a/v1/envelope", parsed.as_str().trim_end_matches('/'));
    let json_env = JsonEnvelope::from(env);

    let resp = state
        .http_client
        .post(url)
        .header("X-Request-Id", &env.trace_id)
        .json(&json_env)
        .send()
        .await
        .map_err(|_| AppError::upstream("Insurer HTTP fallback agent is unreachable."))?;

    if !resp.status().is_success() {
        if let Ok(err_payload) = resp.json::<carelink_types::ErrorPayload>().await {
            let mut app_err = AppError::new(err_payload.code, err_payload.message);
            app_err.retryable = err_payload.retryable;
            app_err.retry_after_ms = err_payload.retry_after_ms;
            return Err(app_err);
        }
        return Err(AppError::upstream("Insurer HTTP fallback returned an error."));
    }

    let body: JsonEnvelope = resp
        .json()
        .await
        .map_err(|_| AppError::upstream("Malformed A2A JSON response from insurer agent."))?;
    Envelope::try_from(body)
}

fn verify_partner_response(
    state: &AppState,
    partner: &PartnerTarget,
    resp: &Envelope,
) -> AppResult<()> {
    let _ = validate_envelope_metadata(
        resp,
        &state.config.agent_id,
        state.config.clock_skew_ms,
        false,
    )?;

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
        verify_envelope_signature(resp, &vk)?;
    } else if state.config.app_env.is_production() {
        return Err(AppError::new(
            ErrorCode::AuthInvalidSignature,
            "Insurer public signing key is not configured.",
        ));
    } else {
        tracing::warn!(
            partner = %partner.agent_id,
            "skipping response signature check in non-production because insurer public key is unset"
        );
    }
    Ok(())
}

fn map_tonic_error(status: tonic::Status) -> AppError {
    if let Ok(payload) = serde_json::from_str::<carelink_types::ErrorPayload>(status.message()) {
        let mut err = AppError::new(payload.code, payload.message);
        err.retryable = payload.retryable;
        err.retry_after_ms = payload.retry_after_ms;
        return err;
    }
    match status.code() {
        tonic::Code::Unauthenticated => {
            AppError::new(ErrorCode::AuthInvalidSignature, "Insurer rejected signature.")
        }
        tonic::Code::PermissionDenied => AppError::new(
            ErrorCode::AuthHospitalSuspended,
            "Hospital is not authorized with this insurer.",
        ),
        tonic::Code::FailedPrecondition => {
            AppError::consent_missing("Insurer requires valid patient consent.")
        }
        tonic::Code::DeadlineExceeded => {
            AppError::new(ErrorCode::MsgExpired, "Insurer request timed out.")
        }
        tonic::Code::ResourceExhausted => AppError::rate_limited(2_000),
        tonic::Code::Unavailable => {
            AppError::upstream("Insurer agent is currently unavailable.")
        }
        _ => AppError::upstream("Insurer agent returned an unexpected error."),
    }
}

pub async fn record_a2a_message(
    state: &AppState,
    env: &Envelope,
    msg_id: Uuid,
    correlation_id: Uuid,
    direction: &str,
    status: &str,
    response_bytes: Option<&[u8]>,
) {
    let peer_id = if direction == "OUT" {
        &env.receiver_id
    } else {
        &env.sender_id
    };
    let hash = envelope_sha256(env);
    let payload_enc = state
        .cipher
        .encrypt_bytes(&env.payload, "a2a:payload")
        .unwrap_or_default();
    let response_enc = response_bytes
        .and_then(|b| state.cipher.encrypt_bytes(b, "a2a:response").ok());
    let created_at =
        DateTime::<Utc>::from_timestamp_millis(env.created_at_ms).unwrap_or_else(Utc::now);
    let expires_at =
        DateTime::<Utc>::from_timestamp_millis(env.expires_at_ms).unwrap_or_else(Utc::now);
    let processed_at = if status == "PROCESSED" {
        Some(Utc::now())
    } else {
        None
    };

    let _ = sqlx::query(
        r#"
        INSERT INTO a2a_messages (
            id, correlation_id, direction, peer_id, type, idempotency_key,
            schema_version, envelope_hash, payload_enc, response_enc, signature,
            status, attempts, created_at, expires_at, processed_at
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,1,$13,$14,$15)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(msg_id)
    .bind(correlation_id)
    .bind(direction)
    .bind(peer_id)
    .bind(message_type_to_str(env.r#type))
    .bind(&env.idempotency_key)
    .bind(&env.schema_version)
    .bind(hash)
    .bind(payload_enc)
    .bind(response_enc)
    .bind(&env.signature)
    .bind(status)
    .bind(created_at)
    .bind(expires_at)
    .bind(processed_at)
    .execute(&state.db)
    .await;
}

async fn mark_outbound_status(state: &AppState, msg_id: Uuid, status: &str, attempts: i32) {
    let _ = sqlx::query(
        r#"
        UPDATE a2a_messages
        SET status = $2, attempts = $3,
            processed_at = CASE WHEN $2 = 'PROCESSED' THEN now() ELSE processed_at END
        WHERE id = $1
        "#,
    )
    .bind(msg_id)
    .bind(status)
    .bind(attempts)
    .execute(&state.db)
    .await;
}

async fn update_partner_health(
    state: &AppState,
    partner_id: Uuid,
    health_status: &str,
    latency_ms: Option<i32>,
) {
    let _ = sqlx::query(
        r#"
        UPDATE insurer_partners
        SET health_status = $2,
            median_latency_ms = COALESCE($3, median_latency_ms),
            last_health_at = now(),
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(partner_id)
    .bind(health_status)
    .bind(latency_ms)
    .execute(&state.db)
    .await;
}
