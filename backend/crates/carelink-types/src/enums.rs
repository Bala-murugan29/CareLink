use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

macro_rules! impl_enum_str {
    ($ty:ty, { $($variant:ident => $str:literal),+ $(,)? }) => {
        impl $ty {
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $str,)+
                }
            }
        }

        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $ty {
            type Err = String;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s.trim().to_ascii_uppercase().as_str() {
                    $($str => Ok(Self::$variant),)+
                    other => Err(format!("invalid {}: {}", stringify!($ty), other)),
                }
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UserRole {
    AdmissionClerk,
    BillingExec,
    HospitalAdmin,
    Auditor,
    ClaimsOfficer,
    RiskAnalyst,
    InsurerAdmin,
    OncallOfficer,
    Patient,
}
impl_enum_str!(UserRole, {
    AdmissionClerk => "ADMISSION_CLERK",
    BillingExec => "BILLING_EXEC",
    HospitalAdmin => "HOSPITAL_ADMIN",
    Auditor => "AUDITOR",
    ClaimsOfficer => "CLAIMS_OFFICER",
    RiskAnalyst => "RISK_ANALYST",
    InsurerAdmin => "INSURER_ADMIN",
    OncallOfficer => "ONCALL_OFFICER",
    Patient => "PATIENT",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EligibilityStatus {
    Active,
    Inactive,
    Lapsed,
    GracePeriod,
    PendingApproval,
    NotFound,
    IdentityMismatch,
    NeedsReview,
}
impl_enum_str!(EligibilityStatus, {
    Active => "ACTIVE",
    Inactive => "INACTIVE",
    Lapsed => "LAPSED",
    GracePeriod => "GRACE_PERIOD",
    PendingApproval => "PENDING_APPROVAL",
    NotFound => "NOT_FOUND",
    IdentityMismatch => "IDENTITY_MISMATCH",
    NeedsReview => "NEEDS_REVIEW",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PremiumStatus {
    Paid,
    Due,
    Overdue,
    Grace,
    NotApplicable,
}
impl_enum_str!(PremiumStatus, {
    Paid => "PAID",
    Due => "DUE",
    Overdue => "OVERDUE",
    Grace => "GRACE",
    NotApplicable => "NOT_APPLICABLE",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Urgency {
    Emergency,
    Urgent,
    Planned,
}
impl_enum_str!(Urgency, {
    Emergency => "EMERGENCY",
    Urgent => "URGENT",
    Planned => "PLANNED",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ServiceCategory {
    Inpatient,
    Daycare,
    Outpatient,
    Maternity,
    Icu,
    Emergency,
}
impl_enum_str!(ServiceCategory, {
    Inpatient => "INPATIENT",
    Daycare => "DAYCARE",
    Outpatient => "OUTPATIENT",
    Maternity => "MATERNITY",
    Icu => "ICU",
    Emergency => "EMERGENCY",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaseState {
    Created,
    ConsentPending,
    ConsentOk,
    EligibilitySent,
    EligibilityReceived,
    PreauthSent,
    PreauthDecided,
    Escalated,
    Resolved,
    Closed,
    Expired,
    Failed,
}
impl_enum_str!(CaseState, {
    Created => "CREATED",
    ConsentPending => "CONSENT_PENDING",
    ConsentOk => "CONSENT_OK",
    EligibilitySent => "ELIGIBILITY_SENT",
    EligibilityReceived => "ELIGIBILITY_RECEIVED",
    PreauthSent => "PREAUTH_SENT",
    PreauthDecided => "PREAUTH_DECIDED",
    Escalated => "ESCALATED",
    Resolved => "RESOLVED",
    Closed => "CLOSED",
    Expired => "EXPIRED",
    Failed => "FAILED",
});

impl CaseState {
    /// Validates transitions against the CareLink TRD Section 5 case state machine.
    pub fn can_transition_to(self, next: CaseState) -> bool {
        if self == next {
            return true;
        }
        if matches!(
            next,
            CaseState::Escalated | CaseState::Expired | CaseState::Failed
        ) {
            return !matches!(self, CaseState::Closed);
        }
        match self {
            CaseState::Created => matches!(
                next,
                CaseState::ConsentPending | CaseState::ConsentOk | CaseState::EligibilitySent
            ),
            CaseState::ConsentPending => matches!(
                next,
                CaseState::ConsentOk | CaseState::EligibilitySent | CaseState::Closed
            ),
            CaseState::ConsentOk => {
                matches!(next, CaseState::EligibilitySent | CaseState::ConsentPending)
            }
            CaseState::EligibilitySent => matches!(
                next,
                CaseState::EligibilityReceived | CaseState::EligibilitySent | CaseState::Closed
            ),
            CaseState::EligibilityReceived => matches!(
                next,
                CaseState::PreauthSent
                    | CaseState::EligibilitySent
                    | CaseState::Resolved
                    | CaseState::Closed
            ),
            CaseState::PreauthSent => matches!(
                next,
                CaseState::PreauthDecided | CaseState::PreauthSent | CaseState::Closed
            ),
            CaseState::PreauthDecided => matches!(
                next,
                CaseState::Closed | CaseState::Resolved | CaseState::PreauthSent
            ),
            CaseState::Escalated => matches!(
                next,
                CaseState::Resolved
                    | CaseState::EligibilitySent
                    | CaseState::PreauthDecided
                    | CaseState::Closed
            ),
            CaseState::Resolved => matches!(next, CaseState::Closed | CaseState::PreauthSent),
            CaseState::Closed => false,
            CaseState::Expired | CaseState::Failed => {
                matches!(next, CaseState::EligibilitySent | CaseState::Closed)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaseOutcome {
    Eligible,
    NotEligible,
    Partial,
    Unresolved,
    EmergencyOverride,
}
impl_enum_str!(CaseOutcome, {
    Eligible => "ELIGIBLE",
    NotEligible => "NOT_ELIGIBLE",
    Partial => "PARTIAL",
    Unresolved => "UNRESOLVED",
    EmergencyOverride => "EMERGENCY_OVERRIDE",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PreAuthDecisionType {
    Approved,
    PartiallyApproved,
    Rejected,
    NeedsReview,
}
impl_enum_str!(PreAuthDecisionType, {
    Approved => "APPROVED",
    PartiallyApproved => "PARTIALLY_APPROVED",
    Rejected => "REJECTED",
    NeedsReview => "NEEDS_REVIEW",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewDecisionAction {
    Approved,
    PartiallyApproved,
    Rejected,
    RequestInfo,
}
impl_enum_str!(ReviewDecisionAction, {
    Approved => "APPROVED",
    PartiallyApproved => "PARTIALLY_APPROVED",
    Rejected => "REJECTED",
    RequestInfo => "REQUEST_INFO",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DecisionSource {
    AutoRules,
    HumanReviewed,
}
impl_enum_str!(DecisionSource, {
    AutoRules => "AUTO_RULES",
    HumanReviewed => "HUMAN_REVIEWED",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NextAction {
    Proceed,
    ProvideDocuments,
    AwaitReview,
    PatientPays,
}
impl_enum_str!(NextAction, {
    Proceed => "PROCEED",
    ProvideDocuments => "PROVIDE_DOCUMENTS",
    AwaitReview => "AWAIT_REVIEW",
    PatientPays => "PATIENT_PAYS",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConsentMethod {
    Otp,
    Esign,
    VerbalRecorded,
    EmergencyImplied,
}
impl_enum_str!(ConsentMethod, {
    Otp => "OTP",
    Esign => "ESIGN",
    VerbalRecorded => "VERBAL_RECORDED",
    EmergencyImplied => "EMERGENCY_IMPLIED",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConsentPurpose {
    InsuranceVerification,
    Preauth,
}
impl_enum_str!(ConsentPurpose, {
    InsuranceVerification => "INSURANCE_VERIFICATION",
    Preauth => "PREAUTH",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocumentKind {
    PolicyCard,
    IdProof,
    AdmissionNote,
    LabReport,
    Other,
}
impl_enum_str!(DocumentKind, {
    PolicyCard => "POLICY_CARD",
    IdProof => "ID_PROOF",
    AdmissionNote => "ADMISSION_NOTE",
    LabReport => "LAB_REPORT",
    Other => "OTHER",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}
impl_enum_str!(Severity, {
    Low => "LOW",
    Medium => "MEDIUM",
    High => "HIGH",
    Critical => "CRITICAL",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EscalationStatus {
    Open,
    Acknowledged,
    Resolved,
    TimedOut,
}
impl_enum_str!(EscalationStatus, {
    Open => "OPEN",
    Acknowledged => "ACKNOWLEDGED",
    Resolved => "RESOLVED",
    TimedOut => "TIMED_OUT",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NotificationChannel {
    Push,
    Sms,
    Whatsapp,
    Email,
    Call,
}
impl_enum_str!(NotificationChannel, {
    Push => "PUSH",
    Sms => "SMS",
    Whatsapp => "WHATSAPP",
    Email => "EMAIL",
    Call => "CALL",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PartnerHealthStatus {
    Up,
    Degraded,
    Down,
}
impl_enum_str!(PartnerHealthStatus, {
    Up => "UP",
    Degraded => "DEGRADED",
    Down => "DOWN",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HospitalNetworkStatus {
    InNetwork,
    OutOfNetwork,
    Suspended,
}
impl_enum_str!(HospitalNetworkStatus, {
    InNetwork => "IN_NETWORK",
    OutOfNetwork => "OUT_OF_NETWORK",
    Suspended => "SUSPENDED",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KeyStatus {
    Active,
    Rotating,
    Revoked,
}
impl_enum_str!(KeyStatus, {
    Active => "ACTIVE",
    Rotating => "ROTATING",
    Revoked => "REVOKED",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RuleKind {
    Coverage,
    Preauth,
    Escalation,
}
impl_enum_str!(RuleKind, {
    Coverage => "COVERAGE",
    Preauth => "PREAUTH",
    Escalation => "ESCALATION",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RuleVersionStatus {
    Draft,
    PendingApproval,
    Active,
    Retired,
}
impl_enum_str!(RuleVersionStatus, {
    Draft => "DRAFT",
    PendingApproval => "PENDING_APPROVAL",
    Active => "ACTIVE",
    Retired => "RETIRED",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskFlagType {
    DuplicateClaim,
    IdentityMismatch,
    UnusualPattern,
    HospitalOutlier,
}
impl_enum_str!(RiskFlagType, {
    DuplicateClaim => "DUPLICATE_CLAIM",
    IdentityMismatch => "IDENTITY_MISMATCH",
    UnusualPattern => "UNUSUAL_PATTERN",
    HospitalOutlier => "HOSPITAL_OUTLIER",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewTaskStatus {
    Open,
    InProgress,
    Done,
    TimedOut,
}
impl_enum_str!(ReviewTaskStatus, {
    Open => "OPEN",
    InProgress => "IN_PROGRESS",
    Done => "DONE",
    TimedOut => "TIMED_OUT",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActorType {
    System,
    User,
    Service,
    Agent,
    InsurerAgent,
}
impl_enum_str!(ActorType, {
    System => "SYSTEM",
    User => "USER",
    Service => "SERVICE",
    Agent => "AGENT",
    InsurerAgent => "INSURER_AGENT",
});
