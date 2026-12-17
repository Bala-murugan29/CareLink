use crate::enums::*;
use crate::models::RuleTraceStep;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// ---------- Hospital Escalation Policy Schema (Backend Schema Section 8) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationCondition {
    pub field: String,
    pub op: String, // == | != | > | >= | < | <= | in
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationWhen {
    pub all: Vec<EscalationCondition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationAction {
    pub route_to: String,
    pub severity: Severity,
    pub sla_minutes: i64,
    pub channels: Vec<NotificationChannel>,
    pub respect_quiet_hours: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationPolicyRule {
    pub rule_id: String,
    pub version: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub when: EscalationWhen,
    pub action: EscalationAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscalationPolicyPayload {
    pub rules: Vec<EscalationPolicyRule>,
}

// ---------- Insurer Pre-Auth Rule Schema (Backend Schema Section 9) ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuleAppliesTo {
    #[serde(default)]
    pub plans: Vec<String>,
    #[serde(default)]
    pub service_category: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleOutcome {
    pub decision: PreAuthDecisionType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validity_hours: Option<u32>,
    #[serde(rename = "else", skip_serializing_if = "Option::is_none")]
    pub else_decision: Option<PreAuthDecisionType>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleDefinition {
    #[serde(default)]
    pub rule_id: Option<String>,
    #[serde(default)]
    pub applies_to: RuleAppliesTo,
    #[serde(default)]
    pub conditions: Vec<String>,
    pub outcome: RuleOutcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleVersion {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub version: i32,
    pub status: RuleVersionStatus,
    pub definition: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_from: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSet {
    pub rule_id: String,
    pub name: String,
    pub kind: RuleKind,
    pub is_active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_version: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applies_to: Option<RuleAppliesTo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<RuleOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub versions: Option<Vec<RuleVersion>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateRuleRequest {
    #[serde(default)]
    pub rule_id: Option<String>,
    pub name: String,
    #[serde(default = "default_preauth_kind")]
    pub kind: RuleKind,
    #[serde(default = "default_true")]
    pub is_active: bool,
    pub applies_to: Option<RuleAppliesTo>,
    pub conditions: Option<Vec<String>>,
    pub outcome: Option<RuleOutcome>,
}

fn default_preauth_kind() -> RuleKind {
    RuleKind::Preauth
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct PublishRuleVersionRequest {
    #[serde(default)]
    pub definition: Option<Value>,
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub status: Option<RuleVersionStatus>,
    #[serde(default)]
    pub approval_note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleSimulationRequest {
    pub rule_id: Option<String>,
    pub plan: String,
    pub service_category: ServiceCategory,
    pub urgency: Urgency,
    pub eligibility_status: EligibilityStatus,
    pub premium_status: PremiumStatus,
    pub network_hospital: bool,
    pub estimated_amount_minor: i64,
    pub risk_score: f64,
    #[serde(default)]
    pub use_past_anonymized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleBatchSummary {
    pub total_tested: i64,
    pub would_approve: i64,
    pub would_review: i64,
    pub would_reject: i64,
    pub changed_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSimulationResponse {
    pub decision: PreAuthDecisionType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validity_hours: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_rule_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<Vec<RuleTraceStep>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch_summary: Option<RuleBatchSummary>,
}
