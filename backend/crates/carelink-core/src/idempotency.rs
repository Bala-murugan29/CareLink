use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use carelink_crypto::sha256_bytes;
use carelink_types::{AppError, AppResult};
use chrono::{Duration, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

#[derive(Debug, FromRow)]
struct IdempotencyRow {
    request_hash: Vec<u8>,
    response_body: serde_json::Value,
    status_code: i32,
}

pub fn extract_idempotency_key(headers: &HeaderMap) -> Option<String> {
    headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 200)
        .map(ToOwned::to_owned)
}

/// Checks whether `(key, scope)` was already processed within its 24h window.
/// Returns `Ok(Some(response))` for an identical replay, or `Err(409 MSG_REPLAY)` if payload differs.
pub async fn check_idempotency(
    pool: &PgPool,
    key: &str,
    scope: &str,
    request_bytes: &[u8],
) -> AppResult<Option<Response>> {
    let req_hash = sha256_bytes(request_bytes);
    let row = sqlx::query_as::<_, IdempotencyRow>(
        r#"
        SELECT request_hash, response_body, status_code
        FROM idempotency_keys
        WHERE key = $1 AND scope = $2 AND expires_at > now()
        "#,
    )
    .bind(key)
    .bind(scope)
    .fetch_optional(pool)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "idempotency lookup failed");
        AppError::internal()
    })?;

    let Some(row) = row else {
        return Ok(None);
    };
    if row.request_hash != req_hash {
        return Err(AppError::conflict(
            "Idempotency-Key was already used with a different request payload.",
        ));
    }
    let status = StatusCode::from_u16(row.status_code as u16).unwrap_or(StatusCode::OK);
    let mut resp = (status, axum::Json(row.response_body)).into_response();
    resp.headers_mut().insert(
        axum::http::header::HeaderName::from_static("x-idempotent-replayed"),
        HeaderValue::from_static("true"),
    );
    Ok(Some(resp))
}

/// Persists a completed write response under `(key, scope)` for 24 hours.
pub async fn store_idempotency<T: Serialize>(
    pool: &PgPool,
    key: &str,
    scope: &str,
    request_bytes: &[u8],
    status: StatusCode,
    body: &T,
) {
    let req_hash = sha256_bytes(request_bytes);
    let Ok(json_body) = serde_json::to_value(body) else {
        return;
    };
    let expires_at = Utc::now() + Duration::hours(24);
    if let Err(e) = sqlx::query(
        r#"
        INSERT INTO idempotency_keys (key, scope, request_hash, response_body, status_code, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (key, scope) DO NOTHING
        "#,
    )
    .bind(key)
    .bind(scope)
    .bind(req_hash)
    .bind(json_body)
    .bind(status.as_u16() as i32)
    .bind(expires_at)
    .execute(pool)
    .await
    {
        tracing::warn!(error = %e, "failed to store idempotency record");
    }
}
