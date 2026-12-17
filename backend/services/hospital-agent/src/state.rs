use axum::extract::FromRef;
use carelink_core::{
    AppEnv, AuthState, CacheClient, EventBus, HisAdapter, MtlsConfig, ObjectStore, OcrAdapter,
    TransportMode,
};
use carelink_crypto::{AgentSigner, FieldCipher};
use carelink_types::{AppError, AppResult};
use metrics_exporter_prometheus::PrometheusHandle;
use sqlx::{PgPool, Postgres, Transaction};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct HospitalConfig {
    pub app_env: AppEnv,
    pub http_bind: String,
    pub grpc_bind: String,
    pub agent_id: String,
    pub default_hospital_id: Uuid,
    pub transport_mode: TransportMode,
    pub clock_skew_ms: i64,
    pub cache_ttl_secs: u64,
    pub mtls: MtlsConfig,
    pub allowed_origins: String,
    pub default_insurer_agent_id: String,
    pub default_insurer_key_id: String,
    pub default_insurer_public_key_pem: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<HospitalConfig>,
    pub db: PgPool,
    pub auth: Arc<AuthState>,
    pub cipher: Arc<FieldCipher>,
    pub signer: Arc<AgentSigner>,
    pub cache: CacheClient,
    pub events: EventBus,
    pub store: Arc<dyn ObjectStore>,
    pub ocr: Arc<dyn OcrAdapter>,
    pub his: Arc<dyn HisAdapter>,
    pub http_client: reqwest::Client,
    pub prometheus: PrometheusHandle,
}

impl FromRef<AppState> for Arc<AuthState> {
    fn from_ref(state: &AppState) -> Self {
        Arc::clone(&state.auth)
    }
}

impl AppState {
    /// Opens a PostgreSQL transaction scoped to `tenant_id` via `app.tenant` for RLS policies.
    pub async fn begin_tenant_tx(&self, tenant_id: Uuid) -> AppResult<Transaction<'_, Postgres>> {
        let mut tx = self.db.begin().await.map_err(|e| {
            tracing::error!(error = %e, "failed to begin hospital db transaction");
            AppError::internal()
        })?;
        sqlx::query("SELECT set_config('app.tenant', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                tracing::error!(error = %e, "failed to set RLS tenant");
                AppError::internal()
            })?;
        Ok(tx)
    }
}
