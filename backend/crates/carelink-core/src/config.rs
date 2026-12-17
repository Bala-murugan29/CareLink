use anyhow::{bail, Context, Result};
use http::{header, HeaderName, HeaderValue, Method};
use secrecy::SecretString;
use std::env;
use std::net::IpAddr;
use std::path::PathBuf;
use tonic::transport::{Certificate, ClientTlsConfig, Identity, ServerTlsConfig};
use tower_http::cors::{AllowOrigin, CorsLayer};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Staging,
    Production,
}

impl AppEnv {
    pub fn from_env() -> Self {
        match env::var("APP_ENV")
            .unwrap_or_else(|_| "development".to_string())
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "production" | "prod" => Self::Production,
            "staging" | "stage" => Self::Staging,
            _ => Self::Development,
        }
    }

    pub fn is_production(self) -> bool {
        self == Self::Production
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    Oidc,
    Dev,
}

impl AuthMode {
    /// Defaults to strict OIDC JWT verification. Refuses `dev` mode when `APP_ENV=production`.
    pub fn from_env(app_env: AppEnv) -> Result<Self> {
        let raw = env::var("AUTH_MODE").unwrap_or_else(|_| "oidc".to_string());
        let mode = match raw.trim().to_ascii_lowercase().as_str() {
            "oidc" => Self::Oidc,
            "dev" => Self::Dev,
            other => bail!("invalid AUTH_MODE '{other}': expected 'oidc' or 'dev'"),
        };
        if mode == Self::Dev && app_env.is_production() {
            bail!("refusing to start with AUTH_MODE=dev when APP_ENV=production");
        }
        Ok(mode)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportMode {
    Grpc,
    Http,
    Dual,
}

impl TransportMode {
    pub fn from_env() -> Self {
        match env::var("A2A_TRANSPORT_MODE")
            .unwrap_or_else(|_| "dual".to_string())
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "grpc" => Self::Grpc,
            "http" => Self::Http,
            _ => Self::Dual,
        }
    }
}

pub fn env_required(name: &str) -> Result<String> {
    let val = env::var(name).with_context(|| format!("missing required env var {name}"))?;
    let trimmed = val.trim();
    if trimmed.is_empty() {
        bail!("required env var {name} cannot be empty");
    }
    Ok(trimmed.to_string())
}

pub fn env_secret(name: &str) -> Result<SecretString> {
    Ok(SecretString::from(env_required(name)?))
}

pub fn env_secret_opt(name: &str) -> Option<SecretString> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(SecretString::from)
}

pub fn env_or(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

pub fn env_parse_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<T>().ok())
        .unwrap_or(default)
}

/// Validates an outbound HTTP(S) URL.
/// Enforces `https` and blocks loopback, link-local metadata, and private IP literals in production.
pub fn validate_outbound_url(raw: &str, app_env: AppEnv, allow_private_dev: bool) -> Result<Url> {
    let parsed = Url::parse(raw.trim()).context("invalid outbound URL")?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        bail!("unsupported URL scheme '{scheme}': only http and https are allowed");
    }
    if app_env.is_production() && scheme != "https" {
        bail!("outbound URLs must use https in production");
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("outbound URL must contain a host"))?;

    let host_lower = host.trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    // Always block cloud metadata host/IP.
    if host_lower == "169.254.169.254" || host_lower == "metadata.google.internal" {
        bail!("metadata endpoint is blocked");
    }

    let block_private = app_env.is_production() || !allow_private_dev;
    if block_private {
        if host_lower == "localhost" || host_lower.ends_with(".local") {
            bail!("loopback/local host is blocked in this environment");
        }
        if let Ok(ip) = host_lower.parse::<IpAddr>() {
            if is_disallowed_ip(ip) {
                bail!("private, loopback, or link-local IP address is blocked");
            }
        }
    }
    Ok(parsed)
}

fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64)
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_disallowed_ip(IpAddr::V4(mapped));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Builds a strict CORS layer from a comma-separated `ALLOWED_ORIGINS` list.
/// Never emits a wildcard origin (`*`) for authenticated APIs.
pub fn build_cors_layer(allowed_origins_csv: &str) -> Result<CorsLayer> {
    let mut origins = Vec::new();
    for entry in allowed_origins_csv.split(',') {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "*" {
            bail!("wildcard '*' is not permitted in ALLOWED_ORIGINS");
        }
        let val = HeaderValue::from_str(trimmed)
            .with_context(|| format!("invalid CORS origin '{trimmed}'"))?;
        origins.push(val);
    }
    if origins.is_empty() {
        origins.push(HeaderValue::from_static("http://localhost:3000"));
        origins.push(HeaderValue::from_static("http://127.0.0.1:3000"));
    }

    let allow_headers = vec![
        header::AUTHORIZATION,
        header::CONTENT_TYPE,
        header::ACCEPT,
        HeaderName::from_static("x-request-id"),
        HeaderName::from_static("idempotency-key"),
        HeaderName::from_static("x-dev-role"),
        HeaderName::from_static("x-dev-subject"),
    ];
    let expose_headers = vec![
        HeaderName::from_static("x-request-id"),
        HeaderName::from_static("x-idempotent-replayed"),
    ];

    Ok(CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(allow_headers)
        .expose_headers(expose_headers)
        .allow_credentials(true))
}

/// Optional mTLS configuration for Tonic gRPC A2A servers and clients.
#[derive(Debug, Clone, Default)]
pub struct MtlsConfig {
    pub cert_path: Option<PathBuf>,
    pub key_path: Option<PathBuf>,
    pub ca_path: Option<PathBuf>,
    pub domain_name: Option<String>,
}

impl MtlsConfig {
    pub fn from_env() -> Self {
        let opt_path = |k: &str| {
            env::var(k)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        Self {
            cert_path: opt_path("MTLS_CERT_PATH"),
            key_path: opt_path("MTLS_KEY_PATH"),
            ca_path: opt_path("MTLS_CA_PATH"),
            domain_name: env::var("MTLS_PEER_DOMAIN")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty()),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.cert_path.is_some() && self.key_path.is_some()
    }

    pub fn server_tls_config(&self) -> Result<Option<ServerTlsConfig>> {
        let (Some(cert_p), Some(key_p)) = (&self.cert_path, &self.key_path) else {
            return Ok(None);
        };
        let cert = std::fs::read(cert_p).context("read MTLS_CERT_PATH")?;
        let key = std::fs::read(key_p).context("read MTLS_KEY_PATH")?;
        let mut cfg = ServerTlsConfig::new().identity(Identity::from_pem(cert, key));
        if let Some(ca_p) = &self.ca_path {
            let ca = std::fs::read(ca_p).context("read MTLS_CA_PATH")?;
            cfg = cfg.client_ca_root(Certificate::from_pem(ca));
        }
        Ok(Some(cfg))
    }

    pub fn client_tls_config(&self) -> Result<Option<ClientTlsConfig>> {
        if self.ca_path.is_none() && !self.is_enabled() {
            return Ok(None);
        }
        let mut cfg = ClientTlsConfig::new();
        if let Some(domain) = &self.domain_name {
            cfg = cfg.domain_name(domain.clone());
        }
        if let Some(ca_p) = &self.ca_path {
            let ca = std::fs::read(ca_p).context("read MTLS_CA_PATH")?;
            cfg = cfg.ca_certificate(Certificate::from_pem(ca));
        }
        if let (Some(cert_p), Some(key_p)) = (&self.cert_path, &self.key_path) {
            let cert = std::fs::read(cert_p).context("read MTLS_CERT_PATH")?;
            let key = std::fs::read(key_p).context("read MTLS_KEY_PATH")?;
            cfg = cfg.identity(Identity::from_pem(cert, key));
        }
        Ok(Some(cfg))
    }
}
