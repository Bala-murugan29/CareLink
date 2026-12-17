use crate::enums::*;
use crate::error::{AppError, AppResult};
use crate::models::{EligibilityResult, PreAuthResponse};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use carelink_proto::{Envelope, MessageType};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// HTTPS/JSON fallback representation of `carelink.a2a.v1.Envelope`.
/// Shares the exact same canonical Ed25519 signature bytes as the gRPC envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonEnvelope {
    pub message_id: String,
    pub correlation_id: String,
    pub idempotency_key: String,
    pub sender_id: String,
    pub receiver_id: String,
    #[serde(rename = "type")]
    pub msg_type: String,
    pub schema_version: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    #[serde(default)]
    pub consent_ref: String,
    #[serde(default)]
    pub trace_id: String,
    /// Base64-encoded payload bytes (identical to `Envelope.payload`).
    pub payload: String,
    /// Base64-encoded 64-byte Ed25519 signature over canonical envelope.
    pub signature: String,
    pub key_id: String,
}

pub fn message_type_to_str(mt: i32) -> &'static str {
    match MessageType::try_from(mt).unwrap_or(MessageType::Unspecified) {
        MessageType::Unspecified => "MESSAGE_TYPE_UNSPECIFIED",
        MessageType::EligibilityRequest => "ELIGIBILITY_REQUEST",
        MessageType::EligibilityResponse => "ELIGIBILITY_RESPONSE",
        MessageType::PreauthRequest => "PREAUTH_REQUEST",
        MessageType::PreauthResponse => "PREAUTH_RESPONSE",
        MessageType::StatusQuery => "STATUS_QUERY",
        MessageType::StatusUpdate => "STATUS_UPDATE",
        MessageType::EscalationNotice => "ESCALATION_NOTICE",
        MessageType::InfoRequest => "INFO_REQUEST",
        MessageType::DocumentBundle => "DOCUMENT_BUNDLE",
        MessageType::Ack => "ACK",
        MessageType::Error => "ERROR",
        MessageType::Ping => "PING",
    }
}

pub fn parse_message_type(raw: &str) -> AppResult<MessageType> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "ELIGIBILITY_REQUEST" => Ok(MessageType::EligibilityRequest),
        "ELIGIBILITY_RESPONSE" => Ok(MessageType::EligibilityResponse),
        "PREAUTH_REQUEST" => Ok(MessageType::PreauthRequest),
        "PREAUTH_RESPONSE" => Ok(MessageType::PreauthResponse),
        "STATUS_QUERY" => Ok(MessageType::StatusQuery),
        "STATUS_UPDATE" => Ok(MessageType::StatusUpdate),
        "ESCALATION_NOTICE" => Ok(MessageType::EscalationNotice),
        "INFO_REQUEST" => Ok(MessageType::InfoRequest),
        "DOCUMENT_BUNDLE" => Ok(MessageType::DocumentBundle),
        "ACK" => Ok(MessageType::Ack),
        "ERROR" => Ok(MessageType::Error),
        "PING" => Ok(MessageType::Ping),
        _ => Err(AppError::bad_request("Unsupported A2A message type.")),
    }
}

impl From<&Envelope> for JsonEnvelope {
    fn from(env: &Envelope) -> Self {
        Self {
            message_id: env.message_id.clone(),
            correlation_id: env.correlation_id.clone(),
            idempotency_key: env.idempotency_key.clone(),
            sender_id: env.sender_id.clone(),
            receiver_id: env.receiver_id.clone(),
            msg_type: message_type_to_str(env.r#type).to_string(),
            schema_version: env.schema_version.clone(),
            created_at_ms: env.created_at_ms,
            expires_at_ms: env.expires_at_ms,
            consent_ref: env.consent_ref.clone(),
            trace_id: env.trace_id.clone(),
            payload: BASE64.encode(&env.payload),
            signature: BASE64.encode(&env.signature),
            key_id: env.key_id.clone(),
        }
    }
}

impl TryFrom<JsonEnvelope> for Envelope {
    type Error = AppError;

    fn try_from(j: JsonEnvelope) -> Result<Self, Self::Error> {
        let mt = parse_message_type(&j.msg_type)?;
        let payload = BASE64
            .decode(j.payload.trim())
            .map_err(|_| AppError::bad_request("Invalid base64 in A2A envelope payload."))?;
        let signature = BASE64
            .decode(j.signature.trim())
            .map_err(|_| AppError::bad_request("Invalid base64 in A2A envelope signature."))?;
        Ok(Envelope {
            message_id: j.message_id,
            correlation_id: j.correlation_id,
            idempotency_key: j.idempotency_key,
            sender_id: j.sender_id,
            receiver_id: j.receiver_id,
            r#type: mt as i32,
            schema_version: j.schema_version,
            created_at_ms: j.created_at_ms,
            expires_at_ms: j.expires_at_ms,
            consent_ref: j.consent_ref,
            trace_id: j.trace_id,
            payload,
            signature,
            key_id: j.key_id,
        })
    }
}

// ---------- Typed A2A Payloads (Backend Schema Section 2.2) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aEligibilityRequest {
    pub case_id: String,
    pub hospital_id: String,
    pub urgency: Urgency,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub national_health_id: Option<String>,
    pub patient_name: String,
    pub date_of_birth: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone_last4: Option<String>,
    pub admission_datetime: DateTime<Utc>,
    pub service_category: ServiceCategory,
    #[serde(default)]
    pub diagnosis_codes: Vec<String>,
}

pub type A2aEligibilityResponse = EligibilityResult;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aDocumentPointer {
    pub id: String,
    pub kind: DocumentKind,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aPreAuthRequest {
    pub case_id: String,
    pub eligibility_ref: String,
    pub policy_number: String,
    pub patient_name: String,
    pub urgency: Urgency,
    pub service_category: ServiceCategory,
    pub procedure_codes: Vec<String>,
    pub diagnosis_codes: Vec<String>,
    pub estimated_amount_minor: i64,
    pub expected_stay_days: u32,
    pub treating_doctor_reg_no: String,
    pub clinical_summary: String,
    #[serde(default)]
    pub documents: Vec<A2aDocumentPointer>,
    pub emergency_flag: bool,
}

pub type A2aPreAuthResponse = PreAuthResponse;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aStatusQuery {
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aStatusUpdate {
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth: Option<PreAuthResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eligibility: Option<EligibilityResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remarks: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aDocumentBundle {
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth_id: Option<String>,
    pub documents: Vec<A2aDocumentPointer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aInfoRequest {
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth_id: Option<String>,
    pub requested_documents: Vec<String>,
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aAck {
    pub ack_message_id: String,
    pub status: String,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A2aPing {
    pub agent_id: String,
    pub supported_versions: Vec<String>,
    pub timestamp_utc: DateTime<Utc>,
}
