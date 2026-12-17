mod a2a_push;
mod engine;
mod grpc_server;
mod handlers;
mod state;

use crate::engine::ensure_bootstrap_hospital_key;
use crate::grpc_server::InsuranceGrpcService;
use crate::state::{AppState, InsurerConfig};
use anyhow::{bail, Context, Result};
use axum::middleware;
use carelink_core::{
    build_cors_layer, env_or, env_parse_or, env_required, env_secret, env_secret_opt,
    validate_outbound_url, AppEnv, AuthConfig, AuthMode, AuthState, CacheClient, EventBus,
    InsurerAdapter, MtlsConfig, TransportMode, DEFAULT_CLOCK_SKEW_MS,
};
use carelink_crypto::{AgentSigner, FieldCipher};
use carelink_proto::InsuranceAgentServer;
use carelink_telemetry::{init_prometheus, init_tracing, request_id_and_metrics_middleware};
use carelink_types::UserRole;
use insurer_pas_generic::GenericRestPasAdapter;
use insurer_pas_mock::MockPasAdapter;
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
    init_tracing("insurance-agent", &log_format);
    let prometheus = init_prometheus();

    let app_env = AppEnv::from_env();
    let auth_mode = AuthMode::from_env(app_env)?;

    let database_url = env_secret("INSURER_DATABASE_URL")
        .or_else(|_| env_secret("DATABASE_URL"))
        .context("INSURER_DATABASE_URL (or DATABASE_URL) must be set")?;
    let enc_key = env_secret("FIELD_ENCRYPTION_KEY_B64")?;
    let blind_key = env_secret("BLIND_INDEX_KEY_B64")?;
    let signing_key = env_secret("INSURER_SIGNING_KEY_B64")
        .or_else(|_| env_secret("AGENT_SIGNING_KEY_B64"))
        .context("INSURER_SIGNING_KEY_B64 (or AGENT_SIGNING_KEY_B64) must be set")?;

    let enc_key_id = env_or("FIELD_ENCRYPTION_KEY_ID", "kms-v1");
    let signing_key_id = env_or("INSURER_KEY_ID", "ins-k1");
    let cipher = Arc::new(FieldCipher::from_base64(enc_key_id, &enc_key, &blind_key)?);
    let signer = Arc::new(AgentSigner::from_secret(signing_key_id, &signing_key)?);

    let db = PgPoolOptions::new()
        .max_connections(env_parse_or("DB_MAX_CONNECTIONS", 16))
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url.expose_secret())
        .await
        .context("failed to connect to Insurer PostgreSQL database")?;

    sqlx::migrate!("../../migrations/insurer")
        .run(&db)
        .await
        .context("failed to run Insurer database migrations")?;

    let auth_cfg = AuthConfig {
        mode: auth_mode,
        app_env,
        oidc_issuer: env_secret_opt("OIDC_ISSUER").map(|s| s.expose_secret().to_string()),
        oidc_audience: env_secret_opt("OIDC_AUDIENCE").map(|s| s.expose_secret().to_string()),
        oidc_jwks_url: env_secret_opt("OIDC_JWKS_URL").map(|s| s.expose_secret().to_string()),
        default_tenant_id: Uuid::nil(),
        default_dev_role: UserRole::InsurerAdmin,
    };
    if let Some(jwks) = &auth_cfg.oidc_jwks_url {
        validate_outbound_url(jwks, app_env, true).context("invalid OIDC_JWKS_URL")?;
    }
    let auth = Arc::new(AuthState::new(auth_cfg)?);

    let redis_url = env_secret_opt("REDIS_URL");
    let cache = CacheClient::connect(redis_url.as_ref().map(|s| s.expose_secret())).await;
    let events = EventBus::connect(std::env::var("NATS_URL").ok().as_deref()).await;

    let pas_adapter_kind = env_or("PAS_ADAPTER", "mock").to_ascii_lowercase();
    let pas: Arc<dyn InsurerAdapter> = match pas_adapter_kind.as_str() {
        "generic" => {
            let base_url = env_required("PAS_BASE_URL")?;
            Arc::new(
                GenericRestPasAdapter::new(&base_url, env_secret_opt("PAS_API_TOKEN"), app_env)
                    .map_err(|e| anyhow::anyhow!("PAS adapter config error: {e}"))?,
            )
        }
        "mock" => {
            if app_env.is_production() {
                bail!("refusing to start with PAS_ADAPTER=mock when APP_ENV=production");
            }
            tracing::warn!("using MockPasAdapter (development/test only)");
            Arc::new(MockPasAdapter::new())
        }
        other => bail!("unsupported PAS_ADAPTER '{other}': expected 'mock' or 'generic'"),
    };

    let config = Arc::new(InsurerConfig {
        app_env,
        http_bind: env_or("INSURER_HTTP_BIND", "0.0.0.0:8082"),
        grpc_bind: env_or("INSURER_GRPC_BIND", "0.0.0.0:50052"),
        agent_id: env_or("INSURER_AGENT_ID", "ins_001"),
        transport_mode: TransportMode::from_env(),
        clock_skew_ms: env_parse_or("A2A_CLOCK_SKEW_MS", DEFAULT_CLOCK_SKEW_MS),
        mtls: MtlsConfig::from_env(),
        allowed_origins: env_or("ALLOWED_ORIGINS", "http://localhost:3000,http://127.0.0.1:3000"),
        default_hospital_agent_id: env_or("DEFAULT_HOSPITAL_AGENT_ID", "hosp_001"),
        default_hospital_key_id: env_or("DEFAULT_HOSPITAL_KEY_ID", "hosp-k1"),
        default_hospital_public_key_pem: std::env::var("DEFAULT_HOSPITAL_PUBLIC_KEY_PEM")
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
        pas,
        http_client,
        prometheus,
    };

    ensure_bootstrap_hospital_key(&state).await?;

    let cors = build_cors_layer(&config.allowed_origins)?;
    let router = handlers::build_router(state.clone())
        .layer(middleware::from_fn(request_id_and_metrics_middleware))
        .layer(cors);

    let http_addr: SocketAddr = config.http_bind.parse().context("invalid INSURER_HTTP_BIND")?;
    let grpc_addr: SocketAddr = config.grpc_bind.parse().context("invalid INSURER_GRPC_BIND")?;

    let http_listener = tokio::net::TcpListener::bind(http_addr).await?;
    tracing::info!(
        http = %http_addr,
        grpc = %grpc_addr,
        agent_id = %config.agent_id,
        "insurance-agent listening"
    );

    let grpc_svc = InsuranceAgentServer::new(InsuranceGrpcService { state });
    let mut tonic_builder = TonicServer::builder();
    if let Some(tls_cfg) = config.mtls.server_tls_config()? {
        tonic_builder = tonic_builder.tls_config(tls_cfg)?;
        tracing::info!("insurance-agent gRPC mTLS enabled");
    }

    let http_server = axum::serve(http_listener, router).with_graceful_shutdown(shutdown_signal());
    let grpc_server = tonic_builder
        .add_service(grpc_svc)
        .serve_with_shutdown(grpc_addr, shutdown_signal());

    tokio::try_join!(
        async { http_server.await.map_err(anyhow::Error::from) },
        async { grpc_server.await.map_err(anyhow::Error::from) }
    )?;

    tracing::info!("insurance-agent stopped cleanly");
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
