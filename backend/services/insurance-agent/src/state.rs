use axum::extract::FromRef;
use carelink_core::{
    AppEnv, AuthState, CacheClient, EventBus, InsurerAdapter, MtlsConfig, TransportMode,
};
use carelink_crypto::{AgentSigner, FieldCipher};
use metrics_exporter_prometheus::PrometheusHandle;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct InsurerConfig {
    pub app_env: AppEnv,
    pub http_bind: String,
    pub grpc_bind: String,
    pub agent_id: String,
    pub transport_mode: TransportMode,
    pub clock_skew_ms: i64,
    pub mtls: MtlsConfig,
    pub allowed_origins: String,
    pub default_hospital_agent_id: String,
    pub default_hospital_key_id: String,
    pub default_hospital_public_key_pem: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<InsurerConfig>,
    pub db: PgPool,
    pub auth: Arc<AuthState>,
    pub cipher: Arc<FieldCipher>,
    pub signer: Arc<AgentSigner>,
    pub cache: CacheClient,
    pub events: EventBus,
    pub pas: Arc<dyn InsurerAdapter>,
    pub http_client: reqwest::Client,
    pub prometheus: PrometheusHandle,
}

impl FromRef<AppState> for Arc<AuthState> {
    fn from_ref(state: &AppState) -> Self {
        Arc::clone(&state.auth)
    }
}
