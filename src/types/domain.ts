// CareLink Agents — Wire Contracts (snake_case) aligned with Backend Schema v1.0 & Database Schema v1.0
// IDs: UUIDv7 strings | Timestamps: RFC 3339 UTC | Money: integer minor units (paise) + currency code

export type PortalId = 'hospital' | 'insurer' | 'oncall' | 'patient';

export type HospitalRole = 'ADMISSION_CLERK' | 'BILLING_EXEC' | 'HOSPITAL_ADMIN' | 'AUDITOR';
export type InsurerRole = 'CLAIMS_OFFICER' | 'RISK_ANALYST' | 'INSURER_ADMIN' | 'AUDITOR';
export type UserRole = HospitalRole | InsurerRole | 'ONCALL_OFFICER' | 'PATIENT';

export interface UserSession {
  mode: 'oidc' | 'review';
  subject: string;
  full_name: string;
  portal: PortalId;
  role: UserRole;
  organization: string;
  shift_label?: string;
}

export type EligibilityStatus =
  | 'ACTIVE'
  | 'INACTIVE'
  | 'LAPSED'
  | 'GRACE_PERIOD'
  | 'PENDING_APPROVAL'
  | 'NOT_FOUND'
  | 'IDENTITY_MISMATCH'
  | 'NEEDS_REVIEW';

export type BannerState = EligibilityStatus | 'VERIFYING' | 'UNREACHABLE';

export type PremiumStatus = 'PAID' | 'DUE' | 'OVERDUE' | 'GRACE' | 'NOT_APPLICABLE';
export type Urgency = 'EMERGENCY' | 'URGENT' | 'PLANNED';
export type ServiceCategory = 'INPATIENT' | 'DAYCARE' | 'OUTPATIENT' | 'MATERNITY' | 'ICU' | 'EMERGENCY';

export type CaseState =
  | 'CREATED'
  | 'CONSENT_PENDING'
  | 'CONSENT_OK'
  | 'ELIGIBILITY_SENT'
  | 'ELIGIBILITY_RECEIVED'
  | 'PREAUTH_SENT'
  | 'PREAUTH_DECIDED'
  | 'ESCALATED'
  | 'RESOLVED'
  | 'CLOSED'
  | 'EXPIRED'
  | 'FAILED';

export type CaseOutcome =
  | 'ELIGIBLE'
  | 'NOT_ELIGIBLE'
  | 'PARTIAL'
  | 'UNRESOLVED'
  | 'EMERGENCY_OVERRIDE';

export type PreAuthDecisionType = 'APPROVED' | 'PARTIALLY_APPROVED' | 'REJECTED' | 'NEEDS_REVIEW';
export type ReviewDecisionAction = 'APPROVED' | 'PARTIALLY_APPROVED' | 'REJECTED' | 'REQUEST_INFO';
export type DecisionSource = 'AUTO_RULES' | 'HUMAN_REVIEWED';
export type NextAction = 'PROCEED' | 'PROVIDE_DOCUMENTS' | 'AWAIT_REVIEW' | 'PATIENT_PAYS';

export type ConsentMethod = 'OTP' | 'ESIGN' | 'VERBAL_RECORDED' | 'EMERGENCY_IMPLIED';
export type ConsentPurpose = 'INSURANCE_VERIFICATION' | 'PREAUTH';
export type DocumentKind = 'POLICY_CARD' | 'ID_PROOF' | 'ADMISSION_NOTE' | 'LAB_REPORT' | 'OTHER';
export type Severity = 'LOW' | 'MEDIUM' | 'HIGH' | 'CRITICAL';
export type EscalationStatus = 'OPEN' | 'ACKNOWLEDGED' | 'RESOLVED' | 'TIMED_OUT';
export type NotificationChannel = 'PUSH' | 'SMS' | 'WHATSAPP' | 'EMAIL' | 'CALL';
export type PartnerHealthStatus = 'UP' | 'DEGRADED' | 'DOWN';
export type HospitalNetworkStatus = 'IN_NETWORK' | 'OUT_OF_NETWORK' | 'SUSPENDED';
export type KeyStatus = 'ACTIVE' | 'ROTATING' | 'REVOKED';
export type RuleKind = 'COVERAGE' | 'PREAUTH' | 'ESCALATION';
export type RuleVersionStatus = 'DRAFT' | 'PENDING_APPROVAL' | 'ACTIVE' | 'RETIRED';
export type RiskFlagType = 'DUPLICATE_CLAIM' | 'IDENTITY_MISMATCH' | 'UNUSUAL_PATTERN' | 'HOSPITAL_OUTLIER';
export type ReviewTaskStatus = 'OPEN' | 'IN_PROGRESS' | 'DONE' | 'TIMED_OUT';
export type ActorType = 'SYSTEM' | 'USER' | 'SERVICE' | 'AGENT' | 'INSURER_AGENT';

export type BackendErrorCode =
  | 'AUTH_INVALID_SIGNATURE'
  | 'AUTH_UNKNOWN_SENDER'
  | 'AUTH_HOSPITAL_SUSPENDED'
  | 'CONSENT_MISSING'
  | 'MSG_EXPIRED'
  | 'MSG_REPLAY'
  | 'SCHEMA_INVALID'
  | 'POLICY_NOT_FOUND'
  | 'IDENTITY_MISMATCH'
  | 'UPSTREAM_UNAVAILABLE'
  | 'RATE_LIMITED'
  | 'INTERNAL'
  | 'ENDPOINT_NOT_CONFIGURED'
  | 'NETWORK_ERROR'
  | 'UNAUTHORIZED'
  | 'FORBIDDEN'
  | 'UNKNOWN';

export interface ErrorPayload {
  code: BackendErrorCode;
  message: string;
  retryable: boolean;
  retry_after_ms?: number;
  request_id?: string;
}

export interface EligibilityEscalationRef {
  escalation_id: string;
  sla_due_at: string;
  assigned_role?: string;
  estimated_minutes?: number;
}

export interface EligibilityResult {
  case_id: string;
  eligibility_ref?: string;
  status: EligibilityStatus;
  policy_valid_from?: string;
  policy_valid_to?: string;
  premium_status: PremiumStatus;
  premium_paid_until?: string;
  plan_name?: string;
  sum_insured_minor?: number;
  balance_sum_insured_minor: number;
  room_rent_limit_minor?: number;
  copay_percent?: number;
  currency?: string;
  waiting_period_flags?: string[];
  network_hospital: boolean;
  cashless_allowed: boolean;
  identity_match_score?: number;
  reason_codes: string[];
  valid_until: string;
  received_at?: string;
  latency_ms?: number;
  escalation?: EligibilityEscalationRef | null;
}

export interface PreAuthResponse {
  case_id: string;
  preauth_id: string;
  decision: PreAuthDecisionType;
  approved_amount_minor?: number;
  estimated_amount_minor?: number;
  currency?: string;
  valid_from?: string;
  valid_to?: string;
  conditions: string[];
  reason_codes: string[];
  requested_documents?: string[];
  decision_source: DecisionSource;
  reviewer_ref?: string;
  next_action: NextAction;
  decided_at?: string;
  procedure_codes?: string[];
  diagnosis_codes?: string[];
  expected_stay_days?: number;
  treating_doctor_reg_no?: string;
  clinical_summary?: string;
}

export interface DocumentRef {
  id: string;
  kind: DocumentKind;
  file_name?: string;
  mime_type: string;
  size_bytes: number;
  extraction_confidence?: number;
  uploaded_by?: string;
  uploaded_at: string;
}

export interface ConsentRecord {
  id: string;
  case_id: string;
  purpose: ConsentPurpose;
  method: ConsentMethod;
  granted_at: string;
  expires_at?: string;
  revoked_at?: string | null;
  captured_by?: string;
}

export interface CaseEvent {
  id: string;
  case_id: string;
  from_state?: CaseState;
  to_state: CaseState;
  actor_type: ActorType;
  actor_id?: string;
  direction?: 'IN' | 'OUT';
  message_type?: string;
  status?: string;
  summary?: string;
  detail?: Record<string, unknown>;
  created_at: string;
}

export interface Escalation {
  id: string;
  case_id: string;
  reason_code: string;
  severity: Severity;
  summary: string;
  what_agent_tried?: string[];
  recommended_next_step?: string;
  assigned_to?: string | null;
  assignee_name?: string | null;
  status: EscalationStatus;
  sla_due_at: string;
  resolution?: string | null;
  resolved_by?: string | null;
  patient_display?: string;
  insurer_name?: string;
  urgency?: Urgency;
  created_at: string;
  resolved_at?: string | null;
}

export interface AuditEntry {
  seq?: number;
  id: string;
  occurred_at: string;
  actor_type: ActorType;
  actor_id: string;
  actor_name?: string;
  action: string;
  entity_type?: string;
  entity_id?: string;
  purpose?: string;
  consent_id?: string | null;
  hospital_name?: string;
  patient_ref?: string;
  description?: string;
  detail?: Record<string, unknown>;
  entry_hash?: string;
}

export interface VerificationCase {
  case_id: string;
  hospital_id?: string;
  insurer_id: string;
  insurer_name?: string;
  patient_name: string;
  patient_initials?: string;
  date_of_birth?: string;
  phone?: string;
  national_health_id?: string;
  policy_number: string;
  member_id?: string | null;
  urgency: Urgency;
  service_category: ServiceCategory;
  admission_datetime: string;
  state: CaseState;
  outcome?: CaseOutcome | null;
  assignee_name?: string | null;
  insurer_unreachable?: boolean;
  last_known_snapshot?: EligibilityResult | null;
  eligibility?: EligibilityResult | null;
  preauth?: PreAuthResponse | null;
  consent?: ConsentRecord | null;
  documents?: DocumentRef[];
  timeline?: CaseEvent[];
  escalations?: Escalation[];
  override_reason?: string | null;
  override_by?: string | null;
  override_at?: string | null;
  created_at: string;
  updated_at: string;
  closed_at?: string | null;
  version?: number;
}

export interface CreateCaseRequest {
  patient: {
    full_name: string;
    date_of_birth: string;
    phone?: string;
    national_health_id?: string;
  };
  insurance: {
    insurer_id: string;
    policy_number: string;
    member_id: string | null;
  };
  urgency: Urgency;
  service_category: ServiceCategory;
  admission_datetime: string;
  diagnosis_codes?: string[];
  consent: {
    method: ConsentMethod;
    captured: boolean;
    otp_code?: string;
    note?: string;
  };
}

export interface CreateCaseResponse {
  case_id: string;
  status: CaseState;
  eta_seconds?: number;
  links?: {
    self?: string;
    ws?: string;
  };
}

export interface PolicyCardScanResponse {
  insurer_id?: string;
  insurer_name?: string;
  policy_number?: string;
  member_id?: string;
  patient_name?: string;
  date_of_birth?: string;
  national_health_id?: string;
  confidence?: Record<string, number>;
  overall_confidence?: number;
}

export interface PreAuthSubmitRequest {
  case_id: string;
  eligibility_ref: string;
  procedure_codes: string[];
  diagnosis_codes: string[];
  estimated_amount_minor: number;
  expected_stay_days: number;
  treating_doctor_reg_no: string;
  clinical_summary: string;
  documents: string[];
  emergency_flag: boolean;
}

export interface InsurerPartner {
  id: string;
  name: string;
  agent_endpoint?: string;
  agent_id?: string;
  public_key_id?: string;
  supports_versions?: string[];
  health_status: PartnerHealthStatus;
  last_health_at?: string;
  median_latency_ms?: number;
  is_active: boolean;
}

export interface HospitalDashboardSummary {
  median_verification_seconds?: number | null;
  avg_verification_seconds?: number | null;
  auto_resolve_rate_percent?: number | null;
  total_cases_today?: number;
  verifying_count?: number;
  needs_attention_count?: number;
  approved_count?: number;
  closed_today_count?: number;
  open_escalations_count?: number;
  insurers_online?: number;
  insurers_total?: number;
  escalations_by_reason?: Array<{ reason: string; count: number }>;
  insurer_response_times?: Array<{ insurer: string; median_seconds: number; p95_seconds?: number }>;
  volume_by_shift?: Array<{ label: string; day: number; night: number }>;
  rejection_trends?: Array<{ date: string; rate_percent: number; count?: number }>;
}

export interface EscalationCondition {
  field: string;
  op: '==' | '!=' | '>' | '>=' | '<' | '<=' | 'in';
  value: string | number | boolean;
}

export interface EscalationPolicyRule {
  rule_id: string;
  version: number;
  name?: string;
  when: {
    all: EscalationCondition[];
  };
  action: {
    route_to: string;
    severity: Severity;
    sla_minutes: number;
    channels: NotificationChannel[];
    respect_quiet_hours: boolean;
  };
}

export interface RosterMember {
  id?: string;
  user_id: string;
  full_name?: string;
  priority: number;
  shift_start: string;
  shift_end: string;
  channels: NotificationChannel[];
  backup_contact?: string;
}

export interface OncallRoster {
  id: string;
  name: string;
  role: string;
  timezone: string;
  quiet_hours?: { start: string; end: string };
  members: RosterMember[];
  created_at?: string;
}

// Insurer Agent contracts
export interface ReviewTask {
  review_id: string;
  preauth_case_id?: string;
  case_ref?: string;
  hospital_id: string;
  hospital_name: string;
  patient_display: string;
  plan_name?: string;
  procedure_summary?: string;
  estimated_amount_minor: number;
  urgency: Urgency;
  priority: Severity;
  risk_score?: number;
  reason?: string;
  assigned_to?: string | null;
  assignee_name?: string | null;
  status: ReviewTaskStatus;
  sla_due_at: string;
  summary?: string;
  acknowledged?: boolean;
  repeat_count?: number;
  created_at: string;
}

export interface RuleTraceStep {
  rule_id: string;
  label: string;
  passed: boolean;
  actual?: string;
  expected?: string;
}

export interface ReviewDetail extends ReviewTask {
  policy_number_masked: string;
  policy_status: EligibilityStatus;
  premium_status: PremiumStatus;
  balance_sum_insured_minor: number;
  waiting_period_summary?: string;
  auto_limit_minor?: number;
  procedure_codes?: string[];
  diagnosis_codes?: string[];
  expected_stay_days?: number;
  treating_doctor_reg_no?: string;
  clinical_summary?: string;
  emergency_flag?: boolean;
  documents_count?: number;
  documents?: DocumentRef[];
  agent_recommendation?: string;
  reason_codes?: string[];
  rule_trace?: RuleTraceStep[];
  similar_past_cases?: Array<{
    case_ref: string;
    procedure: string;
    decision: PreAuthDecisionType;
    amount_minor: number;
    decided_at: string;
  }>;
  hospital_history?: {
    approval_rate_percent?: number;
    avg_claim_minor?: number;
    open_flags?: number;
    total_cases_90d?: number;
  };
  risk_flags?: RiskFlag[];
}

export interface ReviewDecisionRequest {
  decision: ReviewDecisionAction;
  approved_amount_minor?: number;
  conditions?: string[];
  reason_code?: string;
  remarks: string;
  notify_hospital: boolean;
}

export interface HospitalKey {
  id: string;
  key_id: string;
  algorithm: string;
  status: KeyStatus;
  valid_from?: string;
  valid_to?: string;
  created_at: string;
}

export interface HospitalRegistryEntry {
  id: string;
  hospital_code: string;
  name: string;
  registration_no?: string;
  agent_id?: string;
  network_status: HospitalNetworkStatus;
  cashless_enabled: boolean;
  allowed_service_categories?: ServiceCategory[];
  health_status?: PartnerHealthStatus;
  active_key_id?: string;
  key_expires_at?: string;
  keys?: HospitalKey[];
  updated_at?: string;
}

export interface RuleVersion {
  id?: string;
  version: number;
  status: RuleVersionStatus;
  definition: Record<string, unknown>;
  created_by?: string;
  approved_by?: string | null;
  effective_from?: string;
  created_at?: string;
}

export interface RuleSet {
  rule_id: string;
  name: string;
  kind: RuleKind;
  is_active: boolean;
  current_version?: number;
  applies_to?: { plans?: string[]; service_category?: string[] };
  conditions?: string[];
  outcome?: { decision: PreAuthDecisionType; validity_hours?: number; else?: PreAuthDecisionType };
  versions?: RuleVersion[];
  created_at?: string;
}

export interface RuleSimulationRequest {
  rule_id?: string;
  plan: string;
  service_category: ServiceCategory;
  urgency: Urgency;
  eligibility_status: EligibilityStatus;
  premium_status: PremiumStatus;
  network_hospital: boolean;
  estimated_amount_minor: number;
  risk_score: number;
  use_past_anonymized?: boolean;
}

export interface RuleSimulationResponse {
  decision: PreAuthDecisionType;
  validity_hours?: number;
  matched_rule_id?: string;
  trace?: RuleTraceStep[];
  batch_summary?: {
    total_tested: number;
    would_approve: number;
    would_review: number;
    would_reject: number;
    changed_count: number;
  };
}

export interface Threshold {
  id: string;
  plan_id: string;
  plan_name?: string;
  service_category: ServiceCategory;
  urgency: Urgency;
  auto_approve_limit_minor: number;
  risk_score_max: number;
  valid_from?: string;
  valid_to?: string;
}

export interface RiskFlag {
  id: string;
  preauth_case_id: string;
  hospital_name?: string;
  patient_ref?: string;
  flag_type: RiskFlagType;
  score: number;
  detail?: Record<string, unknown>;
  created_at: string;
  reviewed_by?: string | null;
  reviewed_at?: string | null;
}

export interface InsurerMetricsSummary {
  requests_per_minute?: number | null;
  auto_decision_rate_percent?: number | null;
  avg_processing_ms?: number | null;
  needs_review_count?: number;
  sla_at_risk_count?: number;
  active_hospitals?: number;
  total_hospitals?: number;
  open_flags_count?: number;
  throughput_series?: Array<{ label: string; auto: number; review: number }>;
  decision_breakdown?: Array<{ decision: string; count: number }>;
  hospital_heatmap?: Array<{ hospital_id: string; name: string; status: PartnerHealthStatus; volume_1h: number; review_rate_percent?: number }>;
}

export interface PatientAccessEntry {
  id: string;
  accessed_at: string;
  organization: string;
  actor_role: string;
  purpose: string;
  consent_id?: string;
}

export interface CaseWebSocketEvent {
  event: string;
  case_id: string;
  data?: Record<string, unknown>;
  at?: string;
}
