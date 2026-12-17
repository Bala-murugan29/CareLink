//! Structured JSON logging, Prometheus metrics export, and `X-Request-Id` propagation.

use axum::{
    extract::Request,
    http::{header::HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use std::time::Instant;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};
use uuid::Uuid;

pub static REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

#[derive(Debug, Clone)]
pub struct RequestId(pub String);

/// Initializes structured JSON tracing (safe for Loki / OpenTelemetry log collectors).
/// Never log PHI/PII or secrets inside tracing fields.
pub fn init_tracing(service_name: &str, log_format: &str) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,sqlx::query=warn,tower_http=info"));

    let registry = tracing_subscriber::registry().with(filter);
    if log_format.eq_ignore_ascii_case("pretty") {
        let _ = registry.with(fmt::layer().compact()).try_init();
    } else {
        let _ = registry
            .with(fmt::layer().json().with_current_span(true))
            .try_init();
    }
    tracing::info!(service = service_name, "telemetry initialized");
}

/// Installs the global Prometheus recorder and returns a handle for `GET /metrics`.
pub fn init_prometheus() -> PrometheusHandle {
    PrometheusBuilder::new()
        .install_recorder()
        .expect("install Prometheus metrics recorder")
}

/// Middleware that ensures every request carries a sanitized `X-Request-Id`,
/// attaches it to response headers and request extensions, and records latency metrics.
pub async fn request_id_and_metrics_middleware(mut req: Request, next: Next) -> Response {
    let req_id = req
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string());

    req.extensions_mut().insert(RequestId(req_id.clone()));

    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let start = Instant::now();

    let mut response = next.run(req).await;
    let status = response.status().as_u16().to_string();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    metrics::counter!("carelink_http_requests_total", "method" => method.clone(), "status" => status.clone()).increment(1);
    metrics::histogram!("carelink_http_request_duration_ms", "method" => method).record(elapsed_ms);

    if let Ok(val) = HeaderValue::from_str(&req_id) {
        response.headers_mut().insert(REQUEST_ID_HEADER.clone(), val);
    }

    tracing::info!(
        request_id = %req_id,
        path = %path,
        status = %status,
        latency_ms = format_args!("{:.2}", elapsed_ms),
        "http request completed"
    );

    response
}

pub fn extract_request_id(extensions: &http::Extensions) -> String {
    extensions
        .get::<RequestId>()
        .map(|r| r.0.clone())
        .unwrap_or_else(|| Uuid::now_v7().to_string())
}
