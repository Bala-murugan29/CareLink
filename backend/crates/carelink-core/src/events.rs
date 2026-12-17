use async_nats::jetstream::{
    self,
    stream::{Config as StreamConfig, RetentionPolicy, StorageType},
};
use bytes::Bytes;
use carelink_types::CaseWebSocketEvent;
use chrono::Utc;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;
use tokio::sync::broadcast;

/// Durable NATS JetStream publisher paired with an in-process broadcast channel for WebSockets.
///
/// Documented JetStream subjects (Backend Schema Section 7):
/// - `hospital.case.created`
/// - `a2a.out.{insurer_id}`
/// - `a2a.in.{hospital_id}`
/// - `case.state.changed`
/// - `escalation.raised`
/// - `escalation.resolved`
/// - `audit.event`
/// - `dlq.a2a`
#[derive(Clone)]
pub struct EventBus {
    nats: Option<async_nats::Client>,
    js: Option<jetstream::Context>,
    ws_tx: broadcast::Sender<CaseWebSocketEvent>,
}

impl EventBus {
    pub async fn connect(nats_url: Option<&str>) -> Self {
        let (ws_tx, _) = broadcast::channel(1024);
        let Some(url) = nats_url.filter(|s| !s.trim().is_empty()) else {
            tracing::warn!("NATS_URL not configured; using in-process broadcast only");
            return Self {
                nats: None,
                js: None,
                ws_tx,
            };
        };

        match async_nats::connect(url).await {
            Ok(client) => {
                let js = jetstream::new(client.clone());
                ensure_streams(&js).await;
                tracing::info!("connected to NATS JetStream");
                Self {
                    nats: Some(client),
                    js: Some(js),
                    ws_tx,
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "NATS connection failed at startup; falling back to local broadcast");
                Self {
                    nats: None,
                    js: None,
                    ws_tx,
                }
            }
        }
    }

    pub fn subscribe_ws(&self) -> broadcast::Receiver<CaseWebSocketEvent> {
        self.ws_tx.subscribe()
    }

    pub fn nats_client(&self) -> Option<async_nats::Client> {
        self.nats.clone()
    }

    /// Publishes a JSON event to JetStream (and ignores errors if NATS is offline, logging a warning).
    pub async fn publish_durable<T: Serialize>(&self, subject: &str, payload: &T) {
        let Ok(bytes) = serde_json::to_vec(payload) else {
            return;
        };
        if let Some(js) = &self.js {
            match js.publish(subject.to_string(), Bytes::from(bytes)).await {
                Ok(ack_fut) => {
                    if let Err(e) = ack_fut.await {
                        tracing::warn!(subject = %subject, error = %e, "JetStream publish ack failed");
                    }
                }
                Err(e) => {
                    tracing::warn!(subject = %subject, error = %e, "JetStream publish failed");
                }
            }
        }
    }

    /// Broadcasts a live case event to local WebSocket subscribers and `case.state.changed` on NATS.
    pub async fn emit_case_event(&self, event_name: &str, case_id: &str, data: Option<Value>) {
        let ev = CaseWebSocketEvent {
            event: event_name.to_string(),
            case_id: case_id.to_string(),
            data,
            at: Utc::now(),
        };
        let _ = self.ws_tx.send(ev.clone());
        self.publish_durable("case.state.changed", &ev).await;
    }

    pub fn emit_local_ws(&self, ev: CaseWebSocketEvent) {
        let _ = self.ws_tx.send(ev);
    }
}

async fn ensure_streams(js: &jetstream::Context) {
    let streams = [
        (
            "CARELINK_EVENTS",
            vec![
                "hospital.case.created".to_string(),
                "case.state.changed".to_string(),
                "escalation.raised".to_string(),
                "escalation.resolved".to_string(),
                "audit.event".to_string(),
            ],
            Duration::from_secs(7 * 24 * 3600),
        ),
        (
            "CARELINK_A2A",
            vec!["a2a.out.*".to_string(), "a2a.in.*".to_string()],
            Duration::from_secs(7 * 24 * 3600),
        ),
        (
            "CARELINK_DLQ",
            vec!["dlq.a2a".to_string()],
            Duration::from_secs(30 * 24 * 3600),
        ),
    ];

    for (name, subjects, max_age) in streams {
        let cfg = StreamConfig {
            name: name.to_string(),
            subjects,
            retention: RetentionPolicy::Limits,
            storage: StorageType::File,
            max_age,
            ..Default::default()
        };
        if let Err(e) = js.get_or_create_stream(cfg).await {
            tracing::warn!(stream = name, error = %e, "could not provision JetStream stream");
        }
    }
}
