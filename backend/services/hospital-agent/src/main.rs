mod a2a_client;
mod grpc_server;
mod handlers;
mod orchestrator;
mod repo;
mod state;

use crate::grpc_server::HospitalGrpcService;
use crate::repo::ensure_bootstrap_records;
use crate::state::{AppState, HospitalConfig};
use anyhow::{Context, Result};
use axum::middleware;
use carelink_core::{
    build_cors_layer, env_or, env_parse_or, env_secret, env_secret_opt, validate_outbound_url,
    AppEnv, AuthConfig, AuthMode, AuthState, CacheClient, EventBus, HisAdapter, HttpOcrAdapter,
    LocalObjectStore, MtlsConfig, NoopHisAdapter, OcrAdapter, TransportMode,
    UnconfiguredOcrAdapter, DEFAULT_CLOCK_SKEW_MS,
};
use carelink_crypto::{AgentSigner, FieldCipher};
use carelink_proto::HospitalAgentServer;
use carelink_telemetry::{init_prometheus, init_tracing, request_id_and_metrics_middleware};
use carelink_types::UserRole;
use his_fhir::FhirHisAdapter;
use secrecy::ExposeSecret;
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal;
use tonic::transport::Server as TonicServer;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    let _ = rustls::crypto::ring::default_provider().install_default();

    let log_format = env_or("LOG_FORMAT", "json");
    init_tracing("hospital-agent", &log_format);
    let prometheus = init_prometheus();

    let app_env = AppEnv::from_env();
    let auth_mode = AuthMode::from_env(app_env)?;

    let database_url = env_secret("HOSPITAL_DATABASE_URL")
        .or_else(|_| env_secret("DATABASE_URL"))
        .context("HOSPITAL_DATABASE_URL (or DATABASE_URL) must be set")?;
    let enc_key = env_secret("FIELD_ENCRYPTION_KEY_B64")?;
    let blind_key = env_secret("BLIND_INDEX_KEY_B64")?;
    let signing_key = env_secret("HOSPITAL_SIGNING_KEY_B64")
        .or_else(|_| env_secret("AGENT_SIGNING_KEY_B64"))
        .context("HOSPITAL_SIGNING_KEY_B64 (or AGENT_SIGNING_KEY_B64) must be set")?;

    let enc_key_id = env_or("FIELD_ENCRYPTION_KEY_ID", "kms-v1");
    let signing_key_id = env_or("HOSPITAL_KEY_ID", "hosp-k1");
    let default_hospital_id = Uuid::parse_str(&env_or(
        "DEFAULT_HOSPITAL_ID",
        "0193f2a4-0000-7000-8000-000000000001",
    ))
    .context("invalid DEFAULT_HOSPITAL_ID UUID")?;

    let cipher = Arc::new(FieldCipher::from_base64(enc_key_id, &enc_key, &blind_key)?);
    let signer = Arc::new(AgentSigner::from_secret(signing_key_id, &signing_key)?);

    let db = PgPoolOptions::new()
        .max_connections(env_parse_or("DB_MAX_CONNECTIONS", 16))
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url.expose_secret())
        .await
        .context("failed to connect to Hospital PostgreSQL database")?;

    sqlx::migrate!("../../migrations/hospital")
        .run(&db)
        .await
        .context("failed to run Hospital database migrations")?;

    let auth_cfg = AuthConfig {
        mode: auth_mode,
        app_env,
        oidc_issuer: env_secret_opt("OIDC_ISSUER").map(|s| s.expose_secret().to_string()),
        oidc_audience: env_secret_opt("OIDC_AUDIENCE").map(|s| s.expose_secret().to_string()),
        oidc_jwks_url: env_secret_opt("OIDC_JWKS_URL").map(|s| s.expose_secret().to_string()),
        default_tenant_id: default_hospital_id,
        default_dev_role: UserRole::HospitalAdmin,
    };
    if let Some(jwks) = &auth_cfg.oidc_jwks_url {
        validate_outbound_url(jwks, app_env, true).context("invalid OIDC_JWKS_URL")?;
    }
    let auth = Arc::new(AuthState::new(auth_cfg)?);

    let redis_url = env_secret_opt("REDIS_URL");
    let cache = CacheClient::connect(redis_url.as_ref().map(|s| s.expose_secret())).await;
    let events = EventBus::connect(std::env::var("NATS_URL").ok().as_deref()).await;

    let upload_dir = env_or("UPLOAD_DIR", "/tmp/carelink-uploads");
    let store: Arc<dyn carelink_core::ObjectStore> = Arc::new(LocalObjectStore::new(upload_dir)?);

    let ocr: Arc<dyn OcrAdapter> = match std::env::var("OCR_ENDPOINT_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(url) => {
            validate_outbound_url(&url, app_env, true).context("invalid OCR_ENDPOINT_URL")?;
            Arc::new(HttpOcrAdapter::new(url, env_secret_opt("OCR_API_TOKEN"))?)
        }
        None => Arc::new(UnconfiguredOcrAdapter),
    };

    let his: Arc<dyn HisAdapter> = match std::env::var("HIS_FHIR_BASE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(url) => Arc::new(
            FhirHisAdapter::new(&url, env_secret_opt("HIS_FHIR_TOKEN"), app_env)
                .map_err(|e| anyhow::anyhow!("invalid HIS_FHIR_BASE_URL: {e}"))?,
        ),
        None => Arc::new(NoopHisAdapter),
    };

    let config = Arc::new(HospitalConfig {
        app_env,
        http_bind: env_or("HOSPITAL_HTTP_BIND", "0.0.0.0:8081"),
        grpc_bind: env_or("HOSPITAL_GRPC_BIND", "0.0.0.0:50051"),
        agent_id: env_or("HOSPITAL_AGENT_ID", "hosp_001"),
        default_hospital_id,
        transport_mode: TransportMode::from_env(),
        clock_skew_ms: env_parse_or("A2A_CLOCK_SKEW_MS", DEFAULT_CLOCK_SKEW_MS),
        cache_ttl_secs: env_parse_or("ELIGIBILITY_CACHE_TTL_SECS", 900),
        mtls: MtlsConfig::from_env(),
        allowed_origins: env_or("ALLOWED_ORIGINS", "http://localhost:3000,http://127.0.0.1:3000"),
        default_insurer_agent_id: env_or("DEFAULT_INSURER_AGENT_ID", "ins_001"),
        default_insurer_key_id: env_or("DEFAULT_INSURER_KEY_ID", "ins-k1"),
        default_insurer_public_key_pem: std::env::var("DEFAULT_INSURER_PUBLIC_KEY_PEM")
            .ok()
            .map(|s| s.replace("\\n", "\n")),
    });

    let http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()?;

    let state = AppState {
        config: Arc::clone(&config),
        db,
        auth,
        cipher,
        signer,
        cache,
        events,
        store,
        ocr,
        his,
        http_client,
        prometheus,
    };

    ensure_bootstrap_records(&state).await?;

    let cors = build_cors_layer(&config.allowed_origins)?;
    let router = handlers::build_router(state.clone())
        .layer(middleware::from_fn(request_id_and_metrics_middleware))
        .layer(cors);

    let http_addr: SocketAddr = config.http_bind.parse().context("invalid HOSPITAL_HTTP_BIND")?;
    let grpc_addr: SocketAddr = config.grpc_bind.parse().context("invalid HOSPITAL_GRPC_BIND")?;

    let http_listener = tokio::net::TcpListener::bind(http_addr).await?;
    tracing::info!(
        http = %http_addr,
        grpc = %grpc_addr,
        agent_id = %config.agent_id,
        "hospital-agent listening"
    );

    let grpc_svc = HospitalAgentServer::new(HospitalGrpcService { state });
    let mut tonic_builder = TonicServer::builder();
    if let Some(tls_cfg) = config.mtls.server_tls_config()? {
        tonic_builder = tonic_builder.tls_config(tls_cfg)?;
        tracing::info!("hospital-agent gRPC mTLS enabled");
    }

    let http_server = axum::serve(http_listener, router).with_graceful_shutdown(shutdown_signal());
    let grpc_server = tonic_builder
        .add_service(grpc_svc)
        .serve_with_shutdown(grpc_addr, shutdown_signal());

    tokio::try_join!(
        async { http_server.await.map_err(anyhow::Error::from) },
        async { grpc_server.await.map_err(anyhow::Error::from) }
    )?;

    tracing::info!("hospital-agent stopped cleanly");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
