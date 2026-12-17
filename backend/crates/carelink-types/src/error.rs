use axum::response::{IntoResponse, Response};
use axum::Json;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical error codes from Backend Schema Section 6 plus REST auth codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    AuthInvalidSignature,
    AuthUnknownSender,
    AuthHospitalSuspended,
    ConsentMissing,
    MsgExpired,
    MsgReplay,
    SchemaInvalid,
    PolicyNotFound,
    IdentityMismatch,
    UpstreamUnavailable,
    RateLimited,
    Internal,
    Unauthorized,
    Forbidden,
}

impl ErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AuthInvalidSignature => "AUTH_INVALID_SIGNATURE",
            Self::AuthUnknownSender => "AUTH_UNKNOWN_SENDER",
            Self::AuthHospitalSuspended => "AUTH_HOSPITAL_SUSPENDED",
            Self::ConsentMissing => "CONSENT_MISSING",
            Self::MsgExpired => "MSG_EXPIRED",
            Self::MsgReplay => "MSG_REPLAY",
            Self::SchemaInvalid => "SCHEMA_INVALID",
            Self::PolicyNotFound => "POLICY_NOT_FOUND",
            Self::IdentityMismatch => "IDENTITY_MISMATCH",
            Self::UpstreamUnavailable => "UPSTREAM_UNAVAILABLE",
            Self::RateLimited => "RATE_LIMITED",
            Self::Internal => "INTERNAL",
            Self::Unauthorized => "UNAUTHORIZED",
            Self::Forbidden => "FORBIDDEN",
        }
    }

    pub fn http_status(&self) -> StatusCode {
        match self {
            Self::AuthInvalidSignature | Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::AuthUnknownSender | Self::AuthHospitalSuspended | Self::Forbidden => {
                StatusCode::FORBIDDEN
            }
            Self::ConsentMissing => StatusCode::PRECONDITION_FAILED,
            Self::MsgExpired => StatusCode::REQUEST_TIMEOUT,
            Self::MsgReplay => StatusCode::CONFLICT,
            Self::SchemaInvalid => StatusCode::BAD_REQUEST,
            Self::PolicyNotFound => StatusCode::NOT_FOUND,
            Self::IdentityMismatch => StatusCode::UNPROCESSABLE_ENTITY,
            Self::UpstreamUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn grpc_code(&self) -> tonic::Code {
        match self {
            Self::AuthInvalidSignature | Self::Unauthorized => tonic::Code::Unauthenticated,
            Self::AuthUnknownSender | Self::AuthHospitalSuspended | Self::Forbidden => {
                tonic::Code::PermissionDenied
            }
            Self::ConsentMissing => tonic::Code::FailedPrecondition,
            Self::MsgExpired => tonic::Code::DeadlineExceeded,
            Self::MsgReplay => tonic::Code::AlreadyExists,
            Self::SchemaInvalid | Self::IdentityMismatch => tonic::Code::InvalidArgument,
            Self::PolicyNotFound => tonic::Code::NotFound,
            Self::UpstreamUnavailable => tonic::Code::Unavailable,
            Self::RateLimited => tonic::Code::ResourceExhausted,
            Self::Internal => tonic::Code::Internal,
        }
    }

    pub fn default_retryable(&self) -> bool {
        matches!(
            self,
            Self::MsgExpired | Self::UpstreamUnavailable | Self::RateLimited | Self::Internal
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorPayload {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// Application error safe to convert into HTTP or gRPC responses without exposing internals.
#[derive(Debug, Error)]
#[error("{code:?}: {public_message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub public_message: String,
    pub retryable: bool,
    pub retry_after_ms: Option<u32>,
    pub request_id: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            public_message: message.into(),
            retryable: code.default_retryable(),
            retry_after_ms: None,
            request_id: None,
        }
    }

    pub fn with_retry_after(mut self, ms: u32) -> Self {
        self.retry_after_ms = Some(ms);
        self
    }

    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::SchemaInvalid, message)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unauthorized, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Forbidden, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::PolicyNotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::MsgReplay, message)
    }

    pub fn consent_missing(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ConsentMissing, message)
    }

    pub fn upstream(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UpstreamUnavailable, message).with_retry_after(2_000)
    }

    pub fn rate_limited(retry_after_ms: u32) -> Self {
        Self::new(
            ErrorCode::RateLimited,
            "Too many requests. Please try again shortly.",
        )
        .with_retry_after(retry_after_ms)
    }

    /// Always returns a generic message to avoid leaking SQL errors, stack traces, or secrets.
    pub fn internal() -> Self {
        Self::new(
            ErrorCode::Internal,
            "An unexpected error occurred while processing the request.",
        )
    }

    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code,
            message: self.public_message.clone(),
            retryable: self.retryable,
            retry_after_ms: self.retry_after_ms,
            request_id: self.request_id.clone(),
        }
    }

    pub fn into_tonic_status(self) -> tonic::Status {
        let body = serde_json::to_string(&self.to_payload())
            .unwrap_or_else(|_| self.public_message.clone());
        tonic::Status::new(self.code.grpc_code(), body)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.code.http_status();
        (status, Json(self.to_payload())).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
