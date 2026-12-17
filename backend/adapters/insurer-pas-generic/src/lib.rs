//! Generic REST Policy Administration System (PAS) adapter template.
//!
//! Expected upstream endpoints (configured by admin via `PAS_BASE_URL` and optional `PAS_API_TOKEN`):
//! - `POST {base_url}/policies/lookup` -> `PolicyRecord`
//! - `GET  {base_url}/policies/{policy_id}/premium` -> `PremiumRecord`
//! - `POST {base_url}/policies/{policy_id}/coverage` -> `CoverageRecord`

use async_trait::async_trait;
use carelink_core::{
    validate_outbound_url, AdapterError, AppEnv, CoverageContext, CoverageRecord, InsurerAdapter,
    PolicyQuery, PolicyRecord, PremiumRecord,
};
use secrecy::{ExposeSecret, SecretString};
use std::time::Duration;

pub struct GenericRestPasAdapter {
    base_url: String,
    api_token: Option<SecretString>,
    client: reqwest::Client,
}

impl GenericRestPasAdapter {
    pub fn new(
        base_url: &str,
        api_token: Option<SecretString>,
        app_env: AppEnv,
    ) -> Result<Self, AdapterError> {
        let parsed = validate_outbound_url(base_url, app_env, true)
            .map_err(|e| AdapterError::Config(e.to_string()))?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| AdapterError::Config(e.to_string()))?;
        Ok(Self {
            base_url: parsed.as_str().trim_end_matches('/').to_string(),
            api_token,
            client,
        })
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(tok) = &self.api_token {
            req.bearer_auth(tok.expose_secret())
        } else {
            req
        }
    }
}

#[async_trait]
impl InsurerAdapter for GenericRestPasAdapter {
    async fn lookup_policy(&self, query: &PolicyQuery) -> Result<PolicyRecord, AdapterError> {
        let url = format!("{}/policies/lookup", self.base_url);
        let resp = self
            .apply_auth(self.client.post(url).json(query))
            .send()
            .await
            .map_err(|e| AdapterError::Unavailable(e.to_string()))?;
        if resp.status().as_u16() == 404 {
            return Err(AdapterError::NotFound);
        }
        if !resp.status().is_success() {
            return Err(AdapterError::Unavailable(format!(
                "PAS lookup HTTP {}",
                resp.status()
            )));
        }
        resp.json::<PolicyRecord>()
            .await
            .map_err(|e| AdapterError::Protocol(e.to_string()))
    }

    async fn premium_status(&self, policy_id: &str) -> Result<PremiumRecord, AdapterError> {
        let safe_id: String = policy_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        let url = format!("{}/policies/{safe_id}/premium", self.base_url);
        let resp = self
            .apply_auth(self.client.get(url))
            .send()
            .await
            .map_err(|e| AdapterError::Unavailable(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AdapterError::Unavailable(format!(
                "PAS premium HTTP {}",
                resp.status()
            )));
        }
        resp.json::<PremiumRecord>()
            .await
            .map_err(|e| AdapterError::Protocol(e.to_string()))
    }

    async fn coverage(
        &self,
        policy_id: &str,
        ctx: &CoverageContext,
    ) -> Result<CoverageRecord, AdapterError> {
        let safe_id: String = policy_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        let url = format!("{}/policies/{safe_id}/coverage", self.base_url);
        let resp = self
            .apply_auth(self.client.post(url).json(ctx))
            .send()
            .await
            .map_err(|e| AdapterError::Unavailable(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AdapterError::Unavailable(format!(
                "PAS coverage HTTP {}",
                resp.status()
            )));
        }
        resp.json::<CoverageRecord>()
            .await
            .map_err(|e| AdapterError::Protocol(e.to_string()))
    }
}
