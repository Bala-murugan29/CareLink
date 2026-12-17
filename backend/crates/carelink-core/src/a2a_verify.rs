use carelink_crypto::{verify_envelope, AgentSigner};
use carelink_proto::{Envelope, MessageType, CURRENT_SCHEMA_VERSION};
use carelink_types::{AppError, AppResult, ErrorCode};
use chrono::Utc;
use ed25519_dalek::VerifyingKey;
use serde::Serialize;
use uuid::Uuid;

pub const DEFAULT_CLOCK_SKEW_MS: i64 = 60_000;

/// Constructs and Ed25519-signs a new `carelink.a2a.v1.Envelope`.
#[allow(clippy::too_many_arguments)]
pub fn build_signed_envelope<T: Serialize>(
    signer: &AgentSigner,
    sender_id: &str,
    receiver_id: &str,
    correlation_id: &str,
    idempotency_key: &str,
    msg_type: MessageType,
    consent_ref: &str,
    trace_id: &str,
    ttl_ms: i64,
    payload: &T,
) -> AppResult<Envelope> {
    let now_ms = Utc::now().timestamp_millis();
    let payload_bytes = serde_json::to_vec(payload).map_err(|_| AppError::internal())?;
    let mut env = Envelope {
        message_id: Uuid::now_v7().to_string(),
        correlation_id: correlation_id.to_string(),
        idempotency_key: idempotency_key.to_string(),
        sender_id: sender_id.to_string(),
        receiver_id: receiver_id.to_string(),
        r#type: msg_type as i32,
        schema_version: CURRENT_SCHEMA_VERSION.to_string(),
        created_at_ms: now_ms,
        expires_at_ms: now_ms + ttl_ms.max(5_000),
        consent_ref: consent_ref.to_string(),
        trace_id: trace_id.to_string(),
        payload: payload_bytes,
        signature: Vec::new(),
        key_id: String::new(),
    };
    signer.sign_envelope(&mut env);
    Ok(env)
}

/// Validates structural invariants, TTL, clock tolerance, and optional consent reference.
/// (Backend Schema Section 2.3 rules 1, 2, and 5.)
pub fn validate_envelope_metadata(
    env: &Envelope,
    expected_receiver: &str,
    clock_skew_ms: i64,
    require_consent: bool,
) -> AppResult<MessageType> {
    if env.message_id.trim().is_empty()
        || env.correlation_id.trim().is_empty()
        || env.idempotency_key.trim().is_empty()
        || env.sender_id.trim().is_empty()
        || env.key_id.trim().is_empty()
    {
        return Err(AppError::bad_request("A2A envelope is missing required header fields."));
    }
    if Uuid::parse_str(env.message_id.trim()).is_err() {
        return Err(AppError::bad_request("A2A envelope message_id must be a valid UUID."));
    }
    if !expected_receiver.is_empty() && env.receiver_id != expected_receiver {
        return Err(AppError::new(
            ErrorCode::AuthUnknownSender,
            "A2A envelope receiver_id does not match this agent.",
        ));
    }
    let mt = MessageType::try_from(env.r#type)
        .map_err(|_| AppError::bad_request("Unknown A2A message type."))?;
    if mt == MessageType::Unspecified {
        return Err(AppError::bad_request("A2A message type cannot be unspecified."));
    }

    let now_ms = Utc::now().timestamp_millis();
    if env.expires_at_ms <= now_ms {
        return Err(AppError::new(
            ErrorCode::MsgExpired,
            "A2A envelope TTL has expired; resend with a fresh message.",
        ));
    }
    if (now_ms - env.created_at_ms).abs() > clock_skew_ms {
        return Err(AppError::new(
            ErrorCode::MsgExpired,
            "A2A envelope timestamp is outside allowed clock tolerance.",
        ));
    }
    if require_consent && env.consent_ref.trim().is_empty() {
        return Err(AppError::consent_missing(
            "Valid consent_ref is required before accessing or releasing PHI.",
        ));
    }
    Ok(mt)
}

pub fn verify_envelope_signature(env: &Envelope, key: &VerifyingKey) -> AppResult<()> {
    verify_envelope(env, key).map_err(|_| {
        AppError::new(
            ErrorCode::AuthInvalidSignature,
            "A2A envelope Ed25519 signature verification failed.",
        )
    })
}
