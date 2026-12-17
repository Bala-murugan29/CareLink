use crate::enums::*;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    pub minor_units: i64,
    pub currency: String,
}

impl Money {
    pub fn inr(minor_units: i64) -> Self {
        Self {
            minor_units,
            currency: crate::DEFAULT_CURRENCY.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EligibilityEscalationRef {
    pub escalation_id: String,
    pub sla_due_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_minutes: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EligibilityResult {
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eligibility_ref: Option<String>,
    pub status: EligibilityStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_valid_from: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_valid_to: Option<NaiveDate>,
    pub premium_status: PremiumStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premium_paid_until: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sum_insured_minor: Option<i64>,
    pub balance_sum_insured_minor: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_rent_limit_minor: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copay_percent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_period_flags: Option<Vec<String>>,
    pub network_hospital: bool,
    pub cashless_allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity_match_score: Option<f64>,
    pub reason_codes: Vec<String>,
    pub valid_until: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub received_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalation: Option<EligibilityEscalationRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreAuthResponse {
    pub case_id: String,
    pub preauth_id: String,
    pub decision: PreAuthDecisionType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_amount_minor: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_amount_minor: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<DateTime<Utc>>,
    pub conditions: Vec<String>,
    pub reason_codes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_documents: Option<Vec<String>>,
    pub decision_source: DecisionSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer_ref: Option<String>,
    pub next_action: NextAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub procedure_codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnosis_codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_stay_days: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub treating_doctor_reg_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clinical_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRef {
    pub id: String,
    pub kind: DocumentKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    pub mime_type: String,
    pub size_bytes: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extraction_confidence: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploaded_by: Option<String>,
    pub uploaded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsentRecord {
    pub id: String,
    pub case_id: String,
    pub purpose: ConsentPurpose,
    pub method: ConsentMethod,
    pub granted_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseEvent {
    pub id: String,
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_state: Option<CaseState>,
    pub to_state: CaseState,
    pub actor_type: ActorType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Escalation {
    pub id: String,
    pub case_id: String,
    pub reason_code: String,
    pub severity: Severity,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub what_agent_tried: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended_next_step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_name: Option<String>,
    pub status: EscalationStatus,
    pub sla_due_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurer_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub urgency: Option<Urgency>,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<i64>,
    pub id: String,
    pub occurred_at: DateTime<Utc>,
    pub actor_type: ActorType,
    pub actor_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_name: Option<String>,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hospital_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationCase {
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hospital_id: Option<String>,
    pub insurer_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurer_name: Option<String>,
    pub patient_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_initials: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_of_birth: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub national_health_id: Option<String>,
    pub policy_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    pub urgency: Urgency,
    pub service_category: ServiceCategory,
    pub admission_datetime: DateTime<Utc>,
    pub state: CaseState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<CaseOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurer_unreachable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_known_snapshot: Option<EligibilityResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eligibility: Option<EligibilityResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth: Option<PreAuthResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent: Option<ConsentRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents: Option<Vec<DocumentRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Vec<CaseEvent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalations: Option<Vec<Escalation>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
}

// ---------- Hospital REST Request/Response DTOs ----------

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCasePatient {
    pub full_name: String,
    pub date_of_birth: NaiveDate,
    pub phone: Option<String>,
    pub national_health_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCaseInsurance {
    pub insurer_id: String,
    pub policy_number: String,
    pub member_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCaseConsent {
    pub method: ConsentMethod,
    pub captured: bool,
    pub otp_code: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCaseRequest {
    pub patient: CreateCasePatient,
    pub insurance: CreateCaseInsurance,
    pub urgency: Urgency,
    pub service_category: ServiceCategory,
    pub admission_datetime: DateTime<Utc>,
    #[serde(default)]
    pub diagnosis_codes: Vec<String>,
    pub consent: CreateCaseConsent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseLinks {
    #[serde(rename = "self")]
    pub self_link: String,
    pub ws: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCaseResponse {
    pub case_id: String,
    pub status: CaseState,
    pub eta_seconds: u32,
    pub links: CaseLinks,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RecordConsentRequest {
    pub purpose: ConsentPurpose,
    pub method: ConsentMethod,
    pub granted: bool,
    pub otp_code: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordConsentResponse {
    pub consent_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReverifyResponse {
    pub case_id: String,
    pub status: CaseState,
    pub eta_seconds: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreAuthSubmitRequest {
    #[serde(default)]
    pub case_id: Option<String>,
    #[serde(default)]
    pub eligibility_ref: Option<String>,
    pub procedure_codes: Vec<String>,
    pub diagnosis_codes: Vec<String>,
    pub estimated_amount_minor: i64,
    pub expected_stay_days: u32,
    pub treating_doctor_reg_no: String,
    pub clinical_summary: String,
    #[serde(default)]
    pub documents: Vec<String>,
    #[serde(default)]
    pub emergency_flag: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EmergencyOverrideRequest {
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmergencyOverrideResponse {
    pub case_id: String,
    pub outcome: CaseOutcome,
    pub logged_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResolveEscalationRequest {
    pub action: String, // RESOLVE | REASSIGN | REQUEST_INFO
    pub resolution: String,
    pub assignee_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolveEscalationResponse {
    pub id: String,
    pub status: EscalationStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PolicyCardScanResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurer_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insurer_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_of_birth: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub national_health_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<std::collections::HashMap<String, f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overall_confidence: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsurerPartner {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_key_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_versions: Option<Vec<String>>,
    pub health_status: PartnerHealthStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_health_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_latency_ms: Option<i32>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReasonCount {
    pub reason: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsurerResponseTime {
    pub insurer: String,
    pub median_seconds: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p95_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftVolume {
    pub label: String,
    pub day: i64,
    pub night: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectionTrendPoint {
    pub date: String,
    pub rate_percent: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HospitalDashboardSummary {
    pub median_verification_seconds: Option<f64>,
    pub avg_verification_seconds: Option<f64>,
    pub auto_resolve_rate_percent: Option<f64>,
    pub total_cases_today: i64,
    pub verifying_count: i64,
    pub needs_attention_count: i64,
    pub approved_count: i64,
    pub closed_today_count: i64,
    pub open_escalations_count: i64,
    pub insurers_online: i64,
    pub insurers_total: i64,
    pub escalations_by_reason: Vec<ReasonCount>,
    pub insurer_response_times: Vec<InsurerResponseTime>,
    pub volume_by_shift: Vec<ShiftVolume>,
    pub rejection_trends: Vec<RejectionTrendPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterMember {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub user_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_name: Option<String>,
    pub priority: i32,
    pub shift_start: String,
    pub shift_end: String,
    pub channels: Vec<NotificationChannel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_contact: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuietHours {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OncallRoster {
    pub id: String,
    pub name: String,
    pub role: String,
    pub timezone: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet_hours: Option<QuietHours>,
    pub members: Vec<RosterMember>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveOncallRosterRequest {
    pub id: Option<String>,
    pub name: String,
    pub role: String,
    #[serde(default = "default_tz")]
    pub timezone: String,
    pub quiet_hours: Option<QuietHours>,
    #[serde(default)]
    pub members: Vec<RosterMember>,
}

fn default_tz() -> String {
    "Asia/Kolkata".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct RevealFieldRequest {
    pub field: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RevealFieldResponse {
    pub logged: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RevokeConsentRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RevokeConsentResponse {
    pub revoked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PatientAccessEntry {
    pub id: String,
    pub accessed_at: DateTime<Utc>,
    pub organization: String,
    pub actor_role: String,
    pub purpose: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseWebSocketEvent {
    pub event: String,
    pub case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    pub at: DateTime<Utc>,
}

// ---------- Insurer REST Request/Response DTOs ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleTraceStep {
    pub rule_id: String,
    pub label: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewTask {
    pub review_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preauth_case_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_ref: Option<String>,
    pub hospital_id: String,
    pub hospital_name: String,
    pub patient_display: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub procedure_summary: Option<String>,
    pub estimated_amount_minor: i64,
    pub urgency: Urgency,
    pub priority: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_name: Option<String>,
    pub status: ReviewTaskStatus,
    pub sla_due_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acknowledged: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_count: Option<i32>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarPastCase {
    pub case_ref: String,
    pub procedure: String,
    pub decision: PreAuthDecisionType,
    pub amount_minor: i64,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HospitalHistoryStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_rate_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_claim_minor: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_flags: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cases_90d: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskFlag {
    pub id: String,
    pub preauth_case_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hospital_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_ref: Option<String>,
    pub flag_type: RiskFlagType,
    pub score: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDetail {
    #[serde(flatten)]
    pub task: ReviewTask,
    pub policy_number_masked: String,
    pub policy_status: EligibilityStatus,
    pub premium_status: PremiumStatus,
    pub balance_sum_insured_minor: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_period_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_limit_minor: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub procedure_codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnosis_codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_stay_days: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub treating_doctor_reg_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clinical_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emergency_flag: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents: Option<Vec<DocumentRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_recommendation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_trace: Option<Vec<RuleTraceStep>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similar_past_cases: Option<Vec<SimilarPastCase>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hospital_history: Option<HospitalHistoryStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_flags: Option<Vec<RiskFlag>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewDecisionRequest {
    pub decision: ReviewDecisionAction,
    pub approved_amount_minor: Option<i64>,
    #[serde(default)]
    pub conditions: Vec<String>,
    pub reason_code: Option<String>,
    #[serde(default)]
    pub remarks: String,
    #[serde(default = "default_true")]
    pub notify_hospital: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewDecisionResponse {
    pub review_id: String,
    pub status: ReviewTaskStatus,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HospitalKey {
    pub id: String,
    pub key_id: String,
    pub algorithm: String,
    pub status: KeyStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HospitalRegistryEntry {
    pub id: String,
    pub hospital_code: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub network_status: HospitalNetworkStatus,
    pub cashless_enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_service_categories: Option<Vec<ServiceCategory>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_status: Option<PartnerHealthStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_key_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_expires_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<HospitalKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegisterHospitalRequest {
    pub name: String,
    pub hospital_code: String,
    pub registration_no: String,
    pub agent_id: String,
    #[serde(default)]
    pub agent_endpoint: Option<String>,
    pub cashless_enabled: bool,
    #[serde(default)]
    pub allowed_service_categories: Vec<ServiceCategory>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateHospitalStatusRequest {
    pub network_status: Option<HospitalNetworkStatus>,
    pub cashless_enabled: Option<bool>,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegisterHospitalKeyRequest {
    pub key_id: String,
    pub public_key_pem: String,
    #[serde(default = "default_ed25519")]
    pub algorithm: String,
    pub valid_to: Option<DateTime<Utc>>,
    pub reason: Option<String>,
}

fn default_ed25519() -> String {
    "ED25519".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Threshold {
    pub id: String,
    pub plan_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_name: Option<String>,
    pub service_category: ServiceCategory,
    pub urgency: Urgency,
    pub auto_approve_limit_minor: i64,
    pub risk_score_max: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateThresholdsRequest {
    pub items: Vec<Threshold>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThroughputPoint {
    pub label: String,
    pub auto: i64,
    pub review: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionCount {
    pub decision: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HospitalHeatmapItem {
    pub hospital_id: String,
    pub name: String,
    pub status: PartnerHealthStatus,
    pub volume_1h: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_rate_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InsurerMetricsSummary {
    pub requests_per_minute: Option<f64>,
    pub auto_decision_rate_percent: Option<f64>,
    pub avg_processing_ms: Option<f64>,
    pub needs_review_count: i64,
    pub sla_at_risk_count: i64,
    pub active_hospitals: i64,
    pub total_hospitals: i64,
    pub open_flags_count: i64,
    pub throughput_series: Vec<ThroughputPoint>,
    pub decision_breakdown: Vec<DecisionCount>,
    pub hospital_heatmap: Vec<HospitalHeatmapItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub database: &'static str,
}
