use crate::engine::HospitalRecord;
use crate::state::AppState;
use carelink_core::{build_signed_envelope, validate_outbound_url, TransportMode};
use carelink_proto::{Envelope, HospitalAgentClient, MessageType};
use carelink_types::JsonEnvelope;
use std::time::Duration;
use tonic::transport::Endpoint;
use uuid::Uuid;

/// Pushes an async `STATUS_UPDATE` or `INFO_REQUEST` envelope back to a partner hospital agent.
pub async fn push_to_hospital<T: serde::Serialize>(
    state: &AppState,
    hospital: &HospitalRecord,
    correlation_id: &str,
    msg_type: MessageType,
    payload: &T,
) {
    let Ok(env) = build_signed_envelope(
        &state.signer,
        &state.config.agent_id,
        &hospital.agent_id,
        correlation_id,
        &format!("push:{}:{}", correlation_id, Uuid::now_v7()),
        msg_type,
        "",
        correlation_id,
        30_000,
        payload,
    ) else {
        return;
    };

    state
        .events
        .publish_durable(
            &format!("a2a.in.{}", hospital.agent_id),
            &JsonEnvelope::from(&env),
        )
        .await;

    let sent = match state.config.transport_mode {
        TransportMode::Grpc => try_grpc(state, hospital, env.clone()).await,
        TransportMode::Http => try_http(state, hospital, &env).await,
        TransportMode::Dual => {
            if try_grpc(state, hospital, env.clone()).await {
                true
            } else {
                try_http(state, hospital, &env).await
            }
        }
    };

    if !sent {
        tracing::warn!(
            hospital_agent_id = %hospital.agent_id,
            "failed to push async update to hospital agent; queued to dlq.a2a"
        );
        state
            .events
            .publish_durable("dlq.a2a", &JsonEnvelope::from(&env))
            .await;
    }
}

async fn try_grpc(state: &AppState, hospital: &HospitalRecord, env: Envelope) -> bool {
    let Some(uri) = hospital
        .agent_endpoint
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return false;
    };
    if validate_outbound_url(uri, state.config.app_env, true).is_err() {
        return false;
    }
    let Ok(mut ep) = Endpoint::from_shared(uri.to_string()) else {
        return false;
    };
    ep = ep
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(10));
    if let Ok(Some(tls)) = state.config.mtls.client_tls_config() {
        let Ok(configured) = ep.tls_config(tls) else {
            return false;
        };
        ep = configured;
    }
    let Ok(channel) = ep.connect().await else {
        return false;
    };
    let mut client = HospitalAgentClient::new(channel);
    let mt = MessageType::try_from(env.r#type).unwrap_or(MessageType::Unspecified);
    match mt {
        MessageType::StatusUpdate => client.push_status_update(env).await.is_ok(),
        MessageType::InfoRequest => client.request_info(env).await.is_ok(),
        _ => false,
    }
}

async fn try_http(state: &AppState, hospital: &HospitalRecord, env: &Envelope) -> bool {
    let Some(base) = hospital
        .http_endpoint
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return false;
    };
    let Ok(parsed) = validate_outbound_url(base, state.config.app_env, true) else {
        return false;
    };
    let url = format!("{}/a2a/v1/envelope", parsed.as_str().trim_end_matches('/'));
    state
        .http_client
        .post(url)
        .json(&JsonEnvelope::from(env))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}
