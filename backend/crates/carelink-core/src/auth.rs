use crate::config::{AppEnv, AuthMode};
use axum::extract::{FromRef, FromRequestParts};
use carelink_types::{AppError, AppResult, UserRole};
use http::request::Parts;
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub mode: AuthMode,
    pub app_env: AppEnv,
    pub oidc_issuer: Option<String>,
    pub oidc_audience: Option<String>,
    pub oidc_jwks_url: Option<String>,
    pub default_tenant_id: Uuid,
    pub default_dev_role: UserRole,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub subject: String,
    pub full_name: String,
    pub role: UserRole,
    pub tenant_id: Uuid,
    pub is_dev: bool,
}

impl AuthenticatedUser {
    pub fn require_roles(&self, allowed: &[UserRole]) -> AppResult<()> {
        if allowed.contains(&self.role) {
            Ok(())
        } else {
            Err(AppError::forbidden(
                "Your assigned role does not have permission to perform this action.",
            ))
        }
    }
}

struct CachedJwks {
    jwks: JwkSet,
    fetched_at: Instant,
}

pub struct AuthState {
    config: AuthConfig,
    http: reqwest::Client,
    jwks_cache: RwLock<Option<CachedJwks>>,
}

#[derive(Debug, Deserialize)]
struct OidcClaims {
    sub: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    roles: Option<Vec<String>>,
    #[serde(default)]
    realm_access: Option<RealmAccess>,
    #[serde(default)]
    tenant_id: Option<String>,
    #[serde(default)]
    hospital_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RealmAccess {
    #[serde(default)]
    roles: Vec<String>,
}

impl AuthState {
    pub fn new(config: AuthConfig) -> anyhow::Result<Self> {
        if config.mode == AuthMode::Dev && config.app_env.is_production() {
            anyhow::bail!("AUTH_MODE=dev is forbidden in production");
        }
        if config.mode == AuthMode::Oidc {
            if config.oidc_jwks_url.as_deref().unwrap_or("").is_empty() {
                tracing::warn!(
                    "AUTH_MODE=oidc active without OIDC_JWKS_URL; authenticated REST calls will fail until configured"
                );
            }
        } else {
            tracing::warn!(
                default_role = config.default_dev_role.as_str(),
                "AUTH_MODE=dev enabled (development/review only); X-Dev-Role header accepted"
            );
        }

        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()?;

        Ok(Self {
            config,
            http,
            jwks_cache: RwLock::new(None),
        })
    }

    pub fn mode(&self) -> AuthMode {
        self.config.mode
    }

    pub fn default_tenant_id(&self) -> Uuid {
        self.config.default_tenant_id
    }

    pub async fn authenticate_parts(&self, parts: &Parts) -> AppResult<AuthenticatedUser> {
        if self.config.mode == AuthMode::Dev {
            // In dev mode, honor a Bearer JWT if supplied AND OIDC is configured; otherwise accept review headers.
            if let Some(token) = extract_bearer(parts) {
                if self.config.oidc_jwks_url.is_some() {
                    return self.verify_oidc_jwt(token).await;
                }
            }
            let role = parts
                .headers
                .get("x-dev-role")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| UserRole::from_str(s).ok())
                .unwrap_or(self.config.default_dev_role);
            let subject = parts
                .headers
                .get("x-dev-subject")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 128)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("dev:{}", role.as_str().to_ascii_lowercase()));
            return Ok(AuthenticatedUser {
                full_name: format!("Dev {} ({})", role.as_str(), subject),
                subject,
                role,
                tenant_id: self.config.default_tenant_id,
                is_dev: true,
            });
        }

        // Strict OIDC mode: completely ignore X-Dev-* headers.
        let token = extract_bearer(parts)
            .ok_or_else(|| AppError::unauthorized("Missing Authorization Bearer token."))?;
        self.verify_oidc_jwt(token).await
    }

    pub async fn verify_oidc_jwt(&self, token: &str) -> AppResult<AuthenticatedUser> {
        let jwks_url = self
            .config
            .oidc_jwks_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::unauthorized("OIDC verification is not configured."))?;

        let header = decode_header(token)
            .map_err(|_| AppError::unauthorized("Invalid bearer token header."))?;
        if !matches!(
            header.alg,
            Algorithm::RS256 | Algorithm::RS384 | Algorithm::RS512 | Algorithm::ES256 | Algorithm::ES384
        ) {
            return Err(AppError::unauthorized("Unsupported token signing algorithm."));
        }
        let kid = header
            .kid
            .as_deref()
            .ok_or_else(|| AppError::unauthorized("Token header missing key identifier (kid)."))?;

        let jwk = self.find_jwk(jwks_url, kid).await?;
        let decoding_key = DecodingKey::from_jwk(&jwk)
            .map_err(|_| AppError::unauthorized("Unable to load signing key from JWKS."))?;

        let mut validation = Validation::new(header.alg);
        validation.validate_exp = true;
        validation.validate_nbf = true;
        validation.leeway = 30;
        if let Some(iss) = self.config.oidc_issuer.as_deref().filter(|s| !s.is_empty()) {
            validation.set_issuer(&[iss]);
        }
        if let Some(aud) = self
            .config
            .oidc_audience
            .as_deref()
            .filter(|s| !s.is_empty())
        {
            validation.set_audience(&[aud]);
        } else {
            validation.validate_aud = false;
        }

        let data = decode::<OidcClaims>(token, &decoding_key, &validation)
            .map_err(|_| AppError::unauthorized("Invalid or expired bearer token."))?;
        let claims = data.claims;

        let role = resolve_claim_role(&claims)
            .ok_or_else(|| AppError::forbidden("Token does not contain a recognized CareLink role."))?;
        let tenant_id = claims
            .tenant_id
            .as_deref()
            .or(claims.hospital_id.as_deref())
            .and_then(|s| Uuid::parse_str(s).ok())
            .unwrap_or(self.config.default_tenant_id);
        let full_name = claims
            .name
            .or(claims.preferred_username)
            .unwrap_or_else(|| claims.sub.clone());

        Ok(AuthenticatedUser {
            subject: claims.sub,
            full_name,
            role,
            tenant_id,
            is_dev: false,
        })
    }

    async fn find_jwk(&self, jwks_url: &str, kid: &str) -> AppResult<jsonwebtoken::jwk::Jwk> {
        const TTL: Duration = Duration::from_secs(300);
        {
            let guard = self.jwks_cache.read().await;
            if let Some(cached) = guard.as_ref() {
                if cached.fetched_at.elapsed() < TTL {
                    if let Some(found) = cached.jwks.find(kid) {
                        return Ok(found.clone());
                    }
                }
            }
        }

        let resp = self
            .http
            .get(jwks_url)
            .send()
            .await
            .map_err(|_| AppError::upstream("Unable to reach OIDC JWKS endpoint."))?;
        if !resp.status().is_success() {
            return Err(AppError::upstream("OIDC JWKS endpoint returned an error."));
        }
        let jwks: JwkSet = resp
            .json()
            .await
            .map_err(|_| AppError::upstream("Malformed JWKS response from OIDC provider."))?;
        let found = jwks.find(kid).cloned();
        let mut guard = self.jwks_cache.write().await;
        *guard = Some(CachedJwks {
            jwks,
            fetched_at: Instant::now(),
        });
        found.ok_or_else(|| AppError::unauthorized("Token signing key is not recognized."))
    }
}

fn extract_bearer(parts: &Parts) -> Option<&str> {
    let raw = parts.headers.get(http::header::AUTHORIZATION)?.to_str().ok()?;
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

fn resolve_claim_role(claims: &OidcClaims) -> Option<UserRole> {
    if let Some(r) = claims.role.as_deref().and_then(|s| UserRole::from_str(s).ok()) {
        return Some(r);
    }
    if let Some(list) = &claims.roles {
        for r in list {
            if let Ok(parsed) = UserRole::from_str(r) {
                return Some(parsed);
            }
        }
    }
    if let Some(ra) = &claims.realm_access {
        for r in &ra.roles {
            if let Ok(parsed) = UserRole::from_str(r) {
                return Some(parsed);
            }
        }
    }
    None
}

impl<S> FromRequestParts<S> for AuthenticatedUser
where
    S: Send + Sync,
    Arc<AuthState>: FromRef<S>,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let auth = Arc::<AuthState>::from_ref(state);
        auth.authenticate_parts(parts).await
    }
}
