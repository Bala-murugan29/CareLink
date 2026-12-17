use redis::{aio::ConnectionManager, AsyncCommands};
use serde::{de::DeserializeOwned, Serialize};

/// Non-blocking Redis cache wrapper used for short-lived eligibility snapshots and rate limiting.
/// Gracefully degrades when Redis is temporarily unavailable so patient care is never blocked.
#[derive(Clone)]
pub struct CacheClient {
    conn: Option<ConnectionManager>,
}

impl CacheClient {
    pub async fn connect(redis_url: Option<&str>) -> Self {
        let Some(url) = redis_url.filter(|s| !s.trim().is_empty()) else {
            tracing::warn!("REDIS_URL not configured; snapshot caching disabled");
            return Self { conn: None };
        };
        match redis::Client::open(url) {
            Ok(client) => match ConnectionManager::new(client).await {
                Ok(conn) => {
                    tracing::info!("connected to Redis");
                    Self { conn: Some(conn) }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Redis connection failed at startup; continuing without cache");
                    Self { conn: None }
                }
            },
            Err(e) => {
                tracing::warn!(error = %e, "invalid REDIS_URL; continuing without cache");
                Self { conn: None }
            }
        }
    }

    pub async fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let mut conn = self.conn.clone()?;
        let raw: Option<String> = conn.get(key).await.ok()?;
        raw.and_then(|s| serde_json::from_str(&s).ok())
    }

    pub async fn set_json_ex<T: Serialize>(&self, key: &str, value: &T, ttl_seconds: u64) {
        let Some(mut conn) = self.conn.clone() else {
            return;
        };
        let Ok(payload) = serde_json::to_string(value) else {
            return;
        };
        if let Err(e) = conn.set_ex::<_, _, ()>(key, payload, ttl_seconds).await {
            tracing::debug!(error = %e, key = %key, "redis set_ex failed");
        }
    }

    /// Fixed-window rate limiter; returns `true` if allowed, `false` if exceeded.
    pub async fn allow_rate(&self, bucket: &str, limit: i64, window_secs: i64) -> bool {
        let Some(mut conn) = self.conn.clone() else {
            return true;
        };
        let count: i64 = match conn.incr(bucket, 1i64).await {
            Ok(c) => c,
            Err(_) => return true,
        };
        if count == 1 {
            let _: Result<bool, _> = conn.expire(bucket, window_secs).await;
        }
        count <= limit
    }
}
