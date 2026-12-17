use carelink_crypto::{compute_audit_entry_hash, genesis_audit_hash};
use carelink_types::{ActorType, AppError, AppResult};
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Advisory lock key serializing hash-chain tail reads per logical database.
const AUDIT_CHAIN_LOCK_KEY: i64 = 0x4341_5245_4C49_4E4B;

#[derive(Debug, Clone)]
pub struct AuditWrite<'a> {
    pub actor_type: ActorType,
    pub actor_id: &'a str,
    pub action: &'a str,
    pub entity_type: Option<&'a str>,
    pub entity_id: Option<Uuid>,
    pub purpose: Option<&'a str>,
    pub consent_id: Option<Uuid>,
    /// Must NOT contain raw PHI/PII or secrets.
    pub detail: Value,
}

/// Appends a hash-chained row into `audit_log` inside an existing transaction.
pub async fn append_audit_tx(
    tx: &mut Transaction<'_, Postgres>,
    entry: AuditWrite<'_>,
) -> AppResult<Uuid> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(AUDIT_CHAIN_LOCK_KEY)
        .execute(&mut **tx)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "failed to acquire audit chain lock");
            AppError::internal()
        })?;

    let prev_hash: Vec<u8> = sqlx::query_scalar(
        "SELECT entry_hash FROM audit_log ORDER BY seq DESC LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "failed to read previous audit hash");
        AppError::internal()
    })?
    .unwrap_or_else(genesis_audit_hash);

    let id = Uuid::now_v7();
    let occurred_at: DateTime<Utc> = Utc::now();
    let occurred_str = occurred_at.to_rfc3339_opts(SecondsFormat::Micros, true);
    let detail_json = serde_json::to_string(&entry.detail).unwrap_or_else(|_| "{}".to_string());
    let entity_id_str = entry.entity_id.map(|u| u.to_string());
    let consent_id_str = entry.consent_id.map(|u| u.to_string());

    let entry_hash = compute_audit_entry_hash(
        &prev_hash,
        &id.to_string(),
        &occurred_str,
        entry.actor_type.as_str(),
        entry.actor_id,
        entry.action,
        entry.entity_type,
        entity_id_str.as_deref(),
        entry.purpose,
        consent_id_str.as_deref(),
        &detail_json,
    );

    sqlx::query(
        r#"
        INSERT INTO audit_log (
            id, occurred_at, actor_type, actor_id, action,
            entity_type, entity_id, purpose, consent_id, detail, prev_hash, entry_hash
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        "#,
    )
    .bind(id)
    .bind(occurred_at)
    .bind(entry.actor_type.as_str())
    .bind(entry.actor_id)
    .bind(entry.action)
    .bind(entry.entity_type)
    .bind(entry.entity_id)
    .bind(entry.purpose)
    .bind(entry.consent_id)
    .bind(entry.detail)
    .bind(prev_hash)
    .bind(entry_hash)
    .execute(&mut **tx)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "failed to insert audit_log row");
        AppError::internal()
    })?;

    Ok(id)
}

/// Convenience helper opening a short transaction to append an audit entry.
pub async fn append_audit_pool(pool: &PgPool, entry: AuditWrite<'_>) -> AppResult<Uuid> {
    let mut tx = pool.begin().await.map_err(|e| {
        tracing::error!(error = %e, "failed to begin audit tx");
        AppError::internal()
    })?;
    let id = append_audit_tx(&mut tx, entry).await?;
    tx.commit().await.map_err(|e| {
        tracing::error!(error = %e, "failed to commit audit tx");
        AppError::internal()
    })?;
    Ok(id)
}
