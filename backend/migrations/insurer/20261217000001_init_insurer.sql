-- CareLink Agents — Insurer Database Schema (PostgreSQL 16)
-- Forward-only migration managed by sqlx::migrate!

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 4.1 hospital_registry
CREATE TABLE IF NOT EXISTS hospital_registry (
    id                         uuid PRIMARY KEY,
    hospital_code              text NOT NULL UNIQUE,
    name                       text NOT NULL,
    registration_no            text,
    agent_id                   text NOT NULL UNIQUE,
    agent_endpoint             text,
    http_endpoint              text,
    network_status             text NOT NULL DEFAULT 'IN_NETWORK' CHECK (network_status IN (
                                   'IN_NETWORK', 'OUT_OF_NETWORK', 'SUSPENDED'
                               )),
    cashless_enabled           boolean NOT NULL DEFAULT true,
    allowed_service_categories text[] NOT NULL DEFAULT ARRAY[
                                   'INPATIENT', 'DAYCARE', 'OUTPATIENT', 'MATERNITY', 'ICU', 'EMERGENCY'
                               ]::text[],
    health_status              text NOT NULL DEFAULT 'UP' CHECK (health_status IN ('UP', 'DEGRADED', 'DOWN')),
    created_at                 timestamptz NOT NULL DEFAULT now(),
    updated_at                 timestamptz NOT NULL DEFAULT now()
);

-- 4.2 hospital_keys
CREATE TABLE IF NOT EXISTS hospital_keys (
    id          uuid PRIMARY KEY,
    hospital_id uuid NOT NULL REFERENCES hospital_registry(id) ON DELETE CASCADE,
    key_id      text NOT NULL UNIQUE,
    public_key  bytea NOT NULL,
    algorithm   text NOT NULL DEFAULT 'ED25519',
    status      text NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'ROTATING', 'REVOKED')),
    valid_from  timestamptz NOT NULL DEFAULT now(),
    valid_to    timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_hospital_keys_hospital ON hospital_keys (hospital_id, status);

-- 4.3 plans
CREATE TABLE IF NOT EXISTS plans (
    id              uuid PRIMARY KEY,
    code            text NOT NULL UNIQUE,
    name            text NOT NULL,
    coverage_terms  jsonb NOT NULL DEFAULT '{}'::jsonb,
    exclusions      jsonb NOT NULL DEFAULT '[]'::jsonb,
    waiting_periods jsonb NOT NULL DEFAULT '{}'::jsonb,
    effective_from  date NOT NULL DEFAULT CURRENT_DATE,
    effective_to    date,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);

-- 4.4 policies
CREATE TABLE IF NOT EXISTS policies (
    id                 uuid PRIMARY KEY,
    policy_number_enc  bytea NOT NULL,
    policy_number_bidx bytea NOT NULL UNIQUE,
    plan_id            uuid NOT NULL REFERENCES plans(id),
    holder_name_enc    bytea NOT NULL,
    holder_dob_enc     bytea NOT NULL,
    status             text NOT NULL CHECK (status IN (
                           'ACTIVE', 'INACTIVE', 'LAPSED', 'CANCELLED', 'PENDING_APPROVAL'
                       )),
    valid_from         date NOT NULL,
    valid_to           date NOT NULL,
    sum_insured_minor  bigint NOT NULL,
    premium_frequency  text NOT NULL DEFAULT 'ANNUAL',
    grace_period_days  int NOT NULL DEFAULT 30,
    source_system_ref  text,
    version            int NOT NULL DEFAULT 1,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now()
);

-- 4.5 policy_members
CREATE TABLE IF NOT EXISTS policy_members (
    id                      uuid PRIMARY KEY,
    policy_id               uuid NOT NULL REFERENCES policies(id) ON DELETE CASCADE,
    member_id_enc           bytea,
    member_id_bidx          bytea,
    name_enc                bytea NOT NULL,
    dob_enc                 bytea NOT NULL,
    relationship            text NOT NULL DEFAULT 'SELF',
    national_health_id_bidx bytea,
    phone_last4_bidx        bytea,
    status                  text NOT NULL DEFAULT 'ACTIVE',
    joined_on               date NOT NULL DEFAULT CURRENT_DATE,
    waiting_period_end      date
);

CREATE INDEX IF NOT EXISTS idx_policy_members_member ON policy_members (member_id_bidx);
CREATE INDEX IF NOT EXISTS idx_policy_members_nhid ON policy_members (national_health_id_bidx);

-- 4.6 premium_payments
CREATE TABLE IF NOT EXISTS premium_payments (
    id                uuid PRIMARY KEY,
    policy_id         uuid NOT NULL REFERENCES policies(id) ON DELETE CASCADE,
    due_date          date NOT NULL,
    amount_due_minor  bigint NOT NULL,
    paid_amount_minor bigint NOT NULL DEFAULT 0,
    paid_on           date,
    status            text NOT NULL CHECK (status IN ('PAID', 'DUE', 'OVERDUE', 'GRACE', 'WAIVED')),
    payment_ref       text,
    paid_until        date
);

CREATE INDEX IF NOT EXISTS idx_premium_payments_policy ON premium_payments (policy_id, due_date DESC);

-- 4.7 coverage_balances (generated balance_minor = sum_insured - utilised - blocked)
CREATE TABLE IF NOT EXISTS coverage_balances (
    id                uuid PRIMARY KEY,
    policy_id         uuid NOT NULL REFERENCES policies(id) ON DELETE CASCADE,
    member_id         uuid REFERENCES policy_members(id),
    policy_year_start date NOT NULL,
    policy_year_end   date NOT NULL,
    sum_insured_minor bigint NOT NULL,
    utilised_minor    bigint NOT NULL DEFAULT 0,
    blocked_minor     bigint NOT NULL DEFAULT 0,
    balance_minor     bigint GENERATED ALWAYS AS (sum_insured_minor - utilised_minor - blocked_minor) STORED,
    updated_at        timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_coverage_balances_policy ON coverage_balances (policy_id, policy_year_end DESC);

-- 3.14 a2a_messages
CREATE TABLE IF NOT EXISTS a2a_messages (
    id              uuid PRIMARY KEY,
    correlation_id  uuid NOT NULL,
    direction       text NOT NULL CHECK (direction IN ('OUT', 'IN')),
    peer_id         text NOT NULL,
    type            text NOT NULL,
    idempotency_key text NOT NULL,
    schema_version  text NOT NULL DEFAULT '1.0',
    envelope_hash   bytea NOT NULL,
    payload_enc     bytea NOT NULL,
    response_enc    bytea,
    signature       bytea NOT NULL,
    status          text NOT NULL CHECK (status IN ('SENT', 'DELIVERED', 'PROCESSED', 'FAILED', 'EXPIRED')),
    attempts        int NOT NULL DEFAULT 1,
    created_at      timestamptz NOT NULL DEFAULT now(),
    expires_at      timestamptz NOT NULL,
    processed_at    timestamptz,
    UNIQUE (peer_id, idempotency_key, direction)
);

CREATE INDEX IF NOT EXISTS idx_ins_a2a_correlation ON a2a_messages (correlation_id);
CREATE INDEX IF NOT EXISTS idx_ins_a2a_created ON a2a_messages (created_at DESC);

-- 4.15 users (insurer staff)
CREATE TABLE IF NOT EXISTS users (
    id               uuid PRIMARY KEY,
    external_subject text UNIQUE,
    full_name        text NOT NULL,
    role             text NOT NULL CHECK (role IN (
                         'CLAIMS_OFFICER', 'RISK_ANALYST', 'INSURER_ADMIN', 'AUDITOR', 'ONCALL_OFFICER'
                     )),
    is_active        boolean NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);

-- 4.8 incoming_requests
CREATE TABLE IF NOT EXISTS incoming_requests (
    id            uuid PRIMARY KEY,
    hospital_id   uuid NOT NULL REFERENCES hospital_registry(id),
    message_id    uuid REFERENCES a2a_messages(id),
    case_ref      text NOT NULL,
    request_type  text NOT NULL CHECK (request_type IN ('ELIGIBILITY', 'PREAUTH', 'STATUS_QUERY', 'DOCUMENT_BUNDLE')),
    urgency       text NOT NULL DEFAULT 'PLANNED',
    received_at   timestamptz NOT NULL DEFAULT now(),
    responded_at  timestamptz,
    processing_ms int,
    outcome       text
);

CREATE INDEX IF NOT EXISTS idx_incoming_requests_case ON incoming_requests (case_ref, received_at DESC);
CREATE INDEX IF NOT EXISTS idx_incoming_requests_hospital ON incoming_requests (hospital_id, received_at DESC);

ALTER TABLE incoming_requests ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation ON incoming_requests;
CREATE POLICY tenant_isolation ON incoming_requests
    USING (
        CASE
            WHEN current_setting('app.tenant', true) = 'insurer_admin' THEN true
            WHEN current_setting('app.tenant', true) ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                THEN hospital_id = current_setting('app.tenant', true)::uuid
            ELSE false
        END
    );

-- 4.9 eligibility_decisions
CREATE TABLE IF NOT EXISTS eligibility_decisions (
    id                        uuid PRIMARY KEY,
    request_id                uuid NOT NULL REFERENCES incoming_requests(id) ON DELETE CASCADE,
    policy_id                 uuid REFERENCES policies(id),
    policy_ref_external       text,
    status                    text NOT NULL,
    premium_status            text NOT NULL,
    plan_code                 text,
    plan_name                 text,
    sum_insured_minor         bigint,
    balance_sum_insured_minor bigint NOT NULL DEFAULT 0,
    identity_match_score      numeric(4,3),
    network_hospital          boolean NOT NULL DEFAULT false,
    cashless_allowed          boolean NOT NULL DEFAULT false,
    reason_codes              text[] NOT NULL DEFAULT ARRAY[]::text[],
    waiting_period_flags      text[] NOT NULL DEFAULT ARRAY[]::text[],
    rule_trace                jsonb NOT NULL DEFAULT '[]'::jsonb,
    valid_until               timestamptz NOT NULL,
    created_at                timestamptz NOT NULL DEFAULT now()
);

-- 4.11 rule_sets & rule_versions (strict maker-checker constraint)
CREATE TABLE IF NOT EXISTS rule_sets (
    id         uuid PRIMARY KEY,
    slug       text NOT NULL UNIQUE,
    name       text NOT NULL,
    kind       text NOT NULL CHECK (kind IN ('COVERAGE', 'PREAUTH', 'ESCALATION')),
    is_active  boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS rule_versions (
    id            uuid PRIMARY KEY,
    rule_set_id   uuid NOT NULL REFERENCES rule_sets(id) ON DELETE CASCADE,
    version       int NOT NULL,
    definition    jsonb NOT NULL,
    status        text NOT NULL CHECK (status IN ('DRAFT', 'PENDING_APPROVAL', 'ACTIVE', 'RETIRED')),
    created_by    text NOT NULL,
    approved_by   text,
    approval_note text,
    effective_from timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (rule_set_id, version),
    CONSTRAINT chk_maker_checker CHECK (approved_by IS NULL OR approved_by <> created_by)
);

-- 4.10 preauth_cases & preauth_decisions
CREATE TABLE IF NOT EXISTS preauth_cases (
    id                        uuid PRIMARY KEY,
    request_id                uuid NOT NULL REFERENCES incoming_requests(id) ON DELETE CASCADE,
    hospital_id               uuid NOT NULL REFERENCES hospital_registry(id),
    case_ref                  text NOT NULL,
    policy_id                 uuid REFERENCES policies(id),
    policy_number_masked      text NOT NULL,
    policy_number_bidx        bytea NOT NULL,
    patient_display           text NOT NULL,
    plan_code                 text NOT NULL DEFAULT 'GOLD',
    plan_name                 text NOT NULL DEFAULT 'Standard',
    service_category          text NOT NULL DEFAULT 'INPATIENT',
    urgency                   text NOT NULL DEFAULT 'PLANNED',
    eligibility_status        text NOT NULL DEFAULT 'ACTIVE',
    premium_status            text NOT NULL DEFAULT 'PAID',
    balance_sum_insured_minor bigint NOT NULL DEFAULT 0,
    auto_limit_minor          bigint NOT NULL DEFAULT 25000000,
    procedure_codes           text[] NOT NULL DEFAULT ARRAY[]::text[],
    diagnosis_codes_enc       bytea,
    estimated_amount_minor    bigint NOT NULL,
    expected_stay_days        int NOT NULL DEFAULT 1,
    treating_doctor_reg_no    text,
    clinical_summary_enc      bytea,
    documents                 jsonb NOT NULL DEFAULT '[]'::jsonb,
    emergency_flag            boolean NOT NULL DEFAULT false,
    risk_score                numeric(4,3) NOT NULL DEFAULT 0,
    rule_trace                jsonb NOT NULL DEFAULT '[]'::jsonb,
    reason_codes              text[] NOT NULL DEFAULT ARRAY[]::text[],
    status                    text NOT NULL CHECK (status IN ('OPEN', 'DECIDED', 'UNDER_REVIEW', 'EXPIRED')),
    created_at                timestamptz NOT NULL DEFAULT now(),
    updated_at                timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_preauth_cases_policy_bidx
    ON preauth_cases (policy_number_bidx, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_preauth_cases_hospital
    ON preauth_cases (hospital_id, created_at DESC);

CREATE TABLE IF NOT EXISTS preauth_decisions (
    id                    uuid PRIMARY KEY,
    preauth_case_id       uuid NOT NULL REFERENCES preauth_cases(id) ON DELETE CASCADE,
    decision              text NOT NULL CHECK (decision IN ('APPROVED', 'PARTIALLY_APPROVED', 'REJECTED', 'NEEDS_REVIEW')),
    approved_amount_minor bigint,
    conditions            jsonb NOT NULL DEFAULT '[]'::jsonb,
    reason_codes          text[] NOT NULL DEFAULT ARRAY[]::text[],
    remarks               text,
    decision_source       text NOT NULL CHECK (decision_source IN ('AUTO_RULES', 'HUMAN_REVIEWED')),
    rule_version_id       uuid REFERENCES rule_versions(id),
    reviewer_subject      text,
    valid_from            timestamptz,
    valid_to              timestamptz,
    decided_at            timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_ins_preauth_decisions_case
    ON preauth_decisions (preauth_case_id, decided_at DESC);

-- 4.12 thresholds
CREATE TABLE IF NOT EXISTS thresholds (
    id                       uuid PRIMARY KEY,
    plan_id                  text NOT NULL,
    plan_name                text,
    service_category         text NOT NULL,
    urgency                  text NOT NULL,
    auto_approve_limit_minor bigint NOT NULL,
    risk_score_max           numeric(4,3) NOT NULL DEFAULT 0.300,
    valid_from               date,
    valid_to                 date,
    updated_at               timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_thresholds_lookup
    ON thresholds (plan_id, service_category, urgency);

-- 4.13 risk_flags
CREATE TABLE IF NOT EXISTS risk_flags (
    id              uuid PRIMARY KEY,
    preauth_case_id uuid NOT NULL REFERENCES preauth_cases(id) ON DELETE CASCADE,
    flag_type       text NOT NULL CHECK (flag_type IN (
                        'DUPLICATE_CLAIM', 'IDENTITY_MISMATCH', 'UNUSUAL_PATTERN', 'HOSPITAL_OUTLIER'
                    )),
    score           numeric(4,3) NOT NULL,
    detail          jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at      timestamptz NOT NULL DEFAULT now(),
    reviewed_by     text,
    reviewed_at     timestamptz
);

CREATE INDEX IF NOT EXISTS idx_risk_flags_case ON risk_flags (preauth_case_id);
CREATE INDEX IF NOT EXISTS idx_risk_flags_open ON risk_flags (created_at DESC) WHERE reviewed_at IS NULL;

-- 4.14 review_tasks
CREATE TABLE IF NOT EXISTS review_tasks (
    id              uuid PRIMARY KEY,
    preauth_case_id uuid NOT NULL REFERENCES preauth_cases(id) ON DELETE CASCADE,
    priority        text NOT NULL CHECK (priority IN ('LOW', 'MEDIUM', 'HIGH', 'CRITICAL')),
    assigned_to     text,
    assignee_name   text,
    status          text NOT NULL CHECK (status IN ('OPEN', 'IN_PROGRESS', 'DONE', 'TIMED_OUT')),
    sla_due_at      timestamptz NOT NULL,
    summary         text,
    reason          text,
    acknowledged    boolean NOT NULL DEFAULT false,
    repeat_count    int NOT NULL DEFAULT 1,
    created_at      timestamptz NOT NULL DEFAULT now(),
    completed_at    timestamptz
);

CREATE INDEX IF NOT EXISTS idx_review_tasks_open
    ON review_tasks (status, priority, sla_due_at)
    WHERE status IN ('OPEN', 'IN_PROGRESS');

-- 5. audit_log (append-only, SHA-256 hash-chained)
CREATE TABLE IF NOT EXISTS audit_log (
    seq         bigserial PRIMARY KEY,
    id          uuid NOT NULL UNIQUE,
    occurred_at timestamptz NOT NULL DEFAULT now(),
    actor_type  text NOT NULL,
    actor_id    text NOT NULL,
    action      text NOT NULL,
    entity_type text,
    entity_id   uuid,
    purpose     text,
    consent_id  uuid,
    detail      jsonb NOT NULL DEFAULT '{}'::jsonb,
    prev_hash   bytea NOT NULL,
    entry_hash  bytea NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ins_audit_entity ON audit_log (entity_type, entity_id, occurred_at DESC);
CREATE INDEX IF NOT EXISTS idx_ins_audit_action ON audit_log (action, occurred_at DESC);

CREATE OR REPLACE FUNCTION prevent_audit_log_mutation()
RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'audit_log is append-only; UPDATE and DELETE are prohibited';
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_audit_log_immutable ON audit_log;
CREATE TRIGGER trg_audit_log_immutable
    BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION prevent_audit_log_mutation();

REVOKE UPDATE, DELETE ON audit_log FROM PUBLIC;

-- 6. Supporting tables
CREATE TABLE IF NOT EXISTS idempotency_keys (
    key           text NOT NULL,
    scope         text NOT NULL,
    request_hash  bytea NOT NULL,
    response_body jsonb NOT NULL,
    status_code   int NOT NULL,
    expires_at    timestamptz NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (key, scope)
);

CREATE INDEX IF NOT EXISTS idx_ins_idempotency_expires ON idempotency_keys (expires_at);

CREATE TABLE IF NOT EXISTS outbox_events (
    id           uuid PRIMARY KEY,
    subject      text NOT NULL,
    payload      jsonb NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_ins_outbox_unpublished
    ON outbox_events (created_at) WHERE published_at IS NULL;

CREATE TABLE IF NOT EXISTS settings (
    key        text PRIMARY KEY,
    value      jsonb NOT NULL,
    updated_by text,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS data_retention_jobs (
    id         uuid PRIMARY KEY,
    table_name text NOT NULL,
    cutoff     timestamptz NOT NULL,
    status     text NOT NULL,
    run_at     timestamptz NOT NULL DEFAULT now()
);
