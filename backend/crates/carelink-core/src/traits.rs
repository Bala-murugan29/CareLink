use async_trait::async_trait;
use carelink_types::{
    AppError, AppResult, PolicyCardScanResponse, PremiumStatus, ServiceCategory, VerificationCase,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("record not found")]
    NotFound,
    #[error("upstream adapter unavailable: {0}")]
    Unavailable(String),
    #[error("invalid adapter configuration: {0}")]
    Config(String),
    #[error("adapter protocol error: {0}")]
    Protocol(String),
}

// ---------- Insurer PAS Adapter (Backend Schema Section 5) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyQuery {
    pub policy_number: Option<String>,
    pub member_id: Option<String>,
    pub national_health_id: Option<String>,
    pub patient_name: String,
    pub date_of_birth: NaiveDate,
    pub phone_last4: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRecord {
    pub policy_id: String,
    pub policy_number: String,
    pub member_id: Option<String>,
    pub plan_code: String,
    pub plan_name: String,
    pub holder_name: String,
    pub holder_dob: NaiveDate,
    pub phone_last4: Option<String>,
    /// ACTIVE | INACTIVE | LAPSED | CANCELLED | PENDING_APPROVAL
    pub status: String,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub sum_insured_minor: i64,
    pub grace_period_days: i32,
    pub waiting_period_flags: Vec<String>,
    pub room_rent_limit_minor: Option<i64>,
    pub copay_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PremiumRecord {
    pub status: PremiumStatus,
    pub paid_until: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub amount_due_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverageContext {
    pub service_category: ServiceCategory,
    pub diagnosis_codes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverageRecord {
    pub sum_insured_minor: i64,
    pub utilised_minor: i64,
    pub blocked_minor: i64,
    pub balance_minor: i64,
    pub room_rent_limit_minor: Option<i64>,
    pub copay_percent: u32,
    pub exclusions_hit: Vec<String>,
    pub waiting_period_flags: Vec<String>,
}

#[async_trait]
pub trait InsurerAdapter: Send + Sync {
    async fn lookup_policy(&self, query: &PolicyQuery) -> Result<PolicyRecord, AdapterError>;
    async fn premium_status(&self, policy_id: &str) -> Result<PremiumRecord, AdapterError>;
    async fn coverage(
        &self,
        policy_id: &str,
        ctx: &CoverageContext,
    ) -> Result<CoverageRecord, AdapterError>;
}

// ---------- Hospital HIS / EMR Adapter ----------

#[async_trait]
pub trait HisAdapter: Send + Sync {
    async fn push_result(&self, case: &VerificationCase) -> Result<(), AdapterError>;
}

/// Default no-op HIS adapter used when no external HIS/FHIR endpoint is configured.
pub struct NoopHisAdapter;

#[async_trait]
impl HisAdapter for NoopHisAdapter {
    async fn push_result(&self, _case: &VerificationCase) -> Result<(), AdapterError> {
        Ok(())
    }
}

// ---------- Private OCR / Document Extraction Adapter ----------

#[async_trait]
pub trait OcrAdapter: Send + Sync {
    async fn extract_policy_card(
        &self,
        bytes: &[u8],
        mime_type: &str,
    ) -> AppResult<PolicyCardScanResponse>;
}

/// Explicit fallback when no private OCR endpoint is configured.
pub struct UnconfiguredOcrAdapter;

#[async_trait]
impl OcrAdapter for UnconfiguredOcrAdapter {
    async fn extract_policy_card(
        &self,
        _bytes: &[u8],
        _mime_type: &str,
    ) -> AppResult<PolicyCardScanResponse> {
        Err(AppError::upstream(
            "Private OCR extraction service is not configured. Please enter policy details manually.",
        ))
    }
}

/// Calls an administrator-configured private OCR endpoint (never a public third-party API for PHI).
pub struct HttpOcrAdapter {
    endpoint: String,
    bearer_token: Option<secrecy::SecretString>,
    client: reqwest::Client,
}

impl HttpOcrAdapter {
    pub fn new(endpoint: String, bearer_token: Option<secrecy::SecretString>) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        Ok(Self {
            endpoint,
            bearer_token,
            client,
        })
    }
}

#[async_trait]
impl OcrAdapter for HttpOcrAdapter {
    async fn extract_policy_card(
        &self,
        bytes: &[u8],
        mime_type: &str,
    ) -> AppResult<PolicyCardScanResponse> {
        use secrecy::ExposeSecret;
        let part = reqwest::multipart::Part::bytes(bytes.to_vec())
            .file_name("policy_card")
            .mime_str(mime_type)
            .map_err(|_| AppError::bad_request("Unsupported media type for OCR scan."))?;
        let form = reqwest::multipart::Form::new().part("file", part);
        let mut req = self.client.post(&self.endpoint).multipart(form);
        if let Some(tok) = &self.bearer_token {
            req = req.bearer_auth(tok.expose_secret());
        }
        let resp = req
            .send()
            .await
            .map_err(|_| AppError::upstream("Private OCR service is unreachable."))?;
        if !resp.status().is_success() {
            return Err(AppError::upstream("Private OCR service returned an error."));
        }
        resp.json::<PolicyCardScanResponse>()
            .await
            .map_err(|_| AppError::upstream("Private OCR service returned an invalid response."))
    }
}

// ---------- Object Store (Confined Local FS / S3-compatible hook) ----------

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024; // 10 MB

pub const ALLOWED_UPLOAD_MIMES: &[&str] = &[
    "image/jpeg",
    "image/png",
    "image/webp",
    "application/pdf",
];

/// Validates both declared MIME type and file magic bytes against the strict upload allowlist.
pub fn validate_upload(mime_type: &str, data: &[u8]) -> AppResult<&'static str> {
    if data.is_empty() {
        return Err(AppError::bad_request("Uploaded file cannot be empty."));
    }
    if data.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::bad_request(
            "Uploaded file exceeds the 10 MB size limit.",
        ));
    }
    let normalized = mime_type.trim().to_ascii_lowercase();
    let canonical_mime = match normalized.as_str() {
        "image/jpeg" | "image/jpg" => "image/jpeg",
        "image/png" => "image/png",
        "image/webp" => "image/webp",
        "application/pdf" => "application/pdf",
        _ => {
            return Err(AppError::bad_request(
                "Unsupported file type. Allowed formats: JPEG, PNG, WebP, PDF.",
            ));
        }
    };

    let magic_ok = match canonical_mime {
        "image/jpeg" => data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF,
        "image/png" => {
            data.len() >= 8 && data[..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
        }
        "image/webp" => {
            data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP"
        }
        "application/pdf" => data.len() >= 5 && &data[..5] == b"%PDF-",
        _ => false,
    };
    if !magic_ok {
        return Err(AppError::bad_request(
            "File contents do not match the declared file type.",
        ));
    }
    Ok(canonical_mime)
}

#[async_trait]
pub trait ObjectStore: Send + Sync {
    async fn put_object(&self, case_id: Uuid, mime_type: &str, data: &[u8]) -> AppResult<String>;
    async fn get_object(&self, object_key: &str) -> AppResult<Vec<u8>>;
}

/// Filesystem object store strictly confined to a canonicalized base directory.
/// Client-supplied filenames are ignored; keys are always `<case_uuid>/<obj_uuid>.<ext>`.
pub struct LocalObjectStore {
    base_dir: PathBuf,
}

impl LocalObjectStore {
    pub fn new(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        std::fs::create_dir_all(path.as_ref())?;
        let base_dir = std::fs::canonicalize(path.as_ref())?;
        Ok(Self { base_dir })
    }

    fn resolve_confined(&self, key: &str) -> AppResult<PathBuf> {
        if key.is_empty()
            || key.contains("..")
            || key.contains('\\')
            || key.starts_with('/')
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
        {
            return Err(AppError::bad_request("Invalid object storage key."));
        }
        let candidate = self.base_dir.join(key);
        let parent = candidate
            .parent()
            .ok_or_else(|| AppError::bad_request("Invalid object storage path."))?;
        if parent.exists() {
            let canon_parent = std::fs::canonicalize(parent).map_err(|_| AppError::internal())?;
            if !canon_parent.starts_with(&self.base_dir) {
                return Err(AppError::forbidden("Path escapes storage root."));
            }
        }
        if !candidate.starts_with(&self.base_dir) {
            return Err(AppError::forbidden("Path escapes storage root."));
        }
        Ok(candidate)
    }
}

#[async_trait]
impl ObjectStore for LocalObjectStore {
    async fn put_object(&self, case_id: Uuid, mime_type: &str, data: &[u8]) -> AppResult<String> {
        let ext = match mime_type {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "application/pdf" => "pdf",
            _ => "bin",
        };
        let key = format!("{}/{}.{}", case_id, Uuid::now_v7(), ext);
        let target = self.resolve_confined(&key)?;
        if let Some(parent) = target.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|_| AppError::internal())?;
            let canon_parent =
                std::fs::canonicalize(parent).map_err(|_| AppError::internal())?;
            if !canon_parent.starts_with(&self.base_dir) {
                return Err(AppError::forbidden("Path escapes storage root."));
            }
        }
        tokio::fs::write(&target, data)
            .await
            .map_err(|_| AppError::internal())?;
        Ok(key)
    }

    async fn get_object(&self, object_key: &str) -> AppResult<Vec<u8>> {
        let target = self.resolve_confined(object_key)?;
        let canon = std::fs::canonicalize(&target)
            .map_err(|_| AppError::not_found("Document object not found."))?;
        if !canon.starts_with(&self.base_dir) {
            return Err(AppError::forbidden("Path escapes storage root."));
        }
        tokio::fs::read(&canon)
            .await
            .map_err(|_| AppError::not_found("Document object not found."))
    }
}
