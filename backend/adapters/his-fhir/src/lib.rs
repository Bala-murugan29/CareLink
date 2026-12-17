//! HL7 FHIR R4 REST adapter template for pushing verification results back to a Hospital HIS/EMR.

use async_trait::async_trait;
use carelink_core::{validate_outbound_url, AdapterError, AppEnv, HisAdapter};
use carelink_types::VerificationCase;
use chrono::Utc;
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use std::time::Duration;

pub struct FhirHisAdapter {
    base_url: String,
    bearer_token: Option<SecretString>,
    client: reqwest::Client,
}

impl FhirHisAdapter {
    pub fn new(
        base_url: &str,
        bearer_token: Option<SecretString>,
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
            bearer_token,
            client,
        })
    }
}

#[async_trait]
impl HisAdapter for FhirHisAdapter {
    async fn push_result(&self, case: &VerificationCase) -> Result<(), AdapterError> {
        // Minimal FHIR R4 CoverageEligibilityResponse projection (no raw PHI beyond case reference).
        let outcome = match case.outcome {
            Some(carelink_types::CaseOutcome::Eligible) => "complete",
            Some(carelink_types::CaseOutcome::Partial) => "partial",
            _ => "error",
        };
        let payload = json!({
            "resourceType": "CoverageEligibilityResponse",
            "id": case.case_id,
            "status": "active",
            "purpose": ["validation", "benefits"],
            "created": Utc::now().to_rfc3339(),
            "outcome": outcome,
            "disposition": case.eligibility.as_ref().map(|e| e.status.as_str()).unwrap_or("PENDING"),
            "identifier": [{
                "system": "urn:carelink:case",
                "value": case.case_id
            }]
        });

        let url = format!("{}/CoverageEligibilityResponse", self.base_url);
        let mut req = self
            .client
            .post(url)
            .header("Content-Type", "application/fhir+json")
            .json(&payload);
        if let Some(tok) = &self.bearer_token {
            req = req.bearer_auth(tok.expose_secret());
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AdapterError::Unavailable(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AdapterError::Unavailable(format!(
                "FHIR push HTTP {}",
                resp.status()
            )));
        }
        Ok(())
    }
}
