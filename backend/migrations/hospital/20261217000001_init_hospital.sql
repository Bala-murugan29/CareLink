-- CareLink Agents — Hospital Database Schema (PostgreSQL 16)
-- Forward-only migration managed by sqlx::migrate!

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 3.1 hospitals
CREATE TABLE IF NOT EXISTS hospitals (
    id              uuid PRIMARY KEY,
    name            text NOT NULL,
    registration_no text UNIQUE,
    network_code    text,
    timezone        text NOT NULL DEFAULT 'Asia/Kolkata',
    status          text NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'SUSPENDED')),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);

-- 3.2 users
CREATE TABLE IF NOT EXISTS users (
    id               uuid PRIMARY KEY,
    hospital_id      uuid NOT NULL REFERENCES hospitals(id),
    external_subject text UNIQUE,
    full_name        text NOT NULL,
    role             text NOT NULL CHECK (role IN (
                         'ADMISSION_CLERK', 'BILLING_EXEC', 'HOSPITAL_ADMIN', 'AUDITOR', 'ONCALL_OFFICER'
                     )),
    phone_enc        bytea,
    email_enc        bytea,
    language         text NOT NULL DEFAULT 'en',
    is_active        boolean NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);

-- 3.3 patients (PII encrypted via AES-256-GCM; exact lookup via keyed HMAC-SHA256 blind indexes)
CREATE TABLE IF NOT EXISTS patients (
    id                      uuid PRIMARY KEY,
    hospital_id             uuid NOT NULL REFERENCES hospitals(id),
    mrn                     text,
    full_name_enc           bytea NOT NULL,
    dob_enc                 bytea NOT NULL,
    phone_enc               bytea,
    phone_bidx              bytea,
    national_health_id_enc  bytea,
    national_health_id_bidx bytea,
    created_at              timestamptz NOT NULL DEFAULT now(),
    updated_at              timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_patients_hospital_mrn
    ON patients (hospital_id, mrn) WHERE mrn IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_patients_hospital_phone
    ON patients (hospital_id, phone_bidx);
CREATE INDEX IF NOT EXISTS idx_patients_hospital_nhid
    ON patients (hospital_id, national_health_id_bidx);

ALTER TABLE patients ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation ON patients;
CREATE POLICY tenant_isolation ON patients
    USING (hospital_id = NULLIF(current_setting('app.tenant', true), '')::uuid);

-- 3.4 insurer_partners
CREATE TABLE IF NOT EXISTS insurer_partners (
    id                uuid PRIMARY KEY,
    name              text NOT NULL,
    agent_endpoint    text NOT NULL,
    http_endpoint     text,
    agent_id          text NOT NULL UNIQUE,
    public_key_id     text,
    public_key_pem    text,
    supports_versions text[] NOT NULL DEFAULT ARRAY['1.0']::text[],
    health_status     text NOT NULL DEFAULT 'UP' CHECK (health_status IN ('UP', 'DEGRADED', 'DOWN')),
    median_latency_ms int,
    last_health_at    timestamptz,
    is_active         boolean NOT NULL DEFAULT true,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now()
);

-- 3.14 a2a_messages (envelope log)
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

CREATE INDEX IF NOT EXISTS idx_a2a_messages_correlation ON a2a_messages (correlation_id);
CREATE INDEX IF NOT EXISTS idx_a2a_messages_created ON a2a_messages (created_at DESC);

-- 3.5 verification_cases
CREATE TABLE IF NOT EXISTS verification_cases (
    id                  uuid PRIMARY KEY,
    hospital_id         uuid NOT NULL REFERENCES hospitals(id),
    patient_id          uuid NOT NULL REFERENCES patients(id),
    insurer_id          uuid NOT NULL REFERENCES insurer_partners(id),
    policy_number_enc   bytea NOT NULL,
    policy_number_bidx  bytea NOT NULL,
    member_id_enc       bytea,
    urgency             text NOT NULL CHECK (urgency IN ('EMERGENCY', 'URGENT', 'PLANNED')),
    service_category    text NOT NULL,
    admission_at        timestamptz NOT NULL,
    diagnosis_codes_enc bytea,
    state               text NOT NULL,
    outcome             text,
    insurer_unreachable boolean NOT NULL DEFAULT false,
    override_reason     text,
    override_by         text,
    override_at         timestamptz,
    created_by          uuid REFERENCES users(id),
    created_by_subject  text,
    closed_at           timestamptz,
    version             int NOT NULL DEFAULT 1,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_cases_queue
    ON verification_cases (hospital_id, state, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cases_policy
    ON verification_cases (hospital_id, policy_number_bidx);
CREATE INDEX IF NOT EXISTS idx_cases_open
    ON verification_cases (hospital_id, created_at DESC)
    WHERE state NOT IN ('CLOSED', 'EXPIRED', 'FAILED');

ALTER TABLE verification_cases ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation ON verification_cases;
CREATE POLICY tenant_isolation ON verification_cases
    USING (hospital_id = NULLIF(current_setting('app.tenant', true), '')::uuid);

-- 3.6 eligibility_checks
CREATE TABLE IF NOT EXISTS eligibility_checks (
    id                        uuid PRIMARY KEY,
    case_id                   uuid NOT NULL REFERENCES verification_cases(id) ON DELETE CASCADE,
    request_message_id        uuid REFERENCES a2a_messages(id),
    response_message_id       uuid REFERENCES a2a_messages(id),
    status                    text NOT NULL,
    premium_status            text NOT NULL,
    plan_name                 text,
    policy_valid_from         date,
    policy_valid_to           date,
    premium_paid_until        date,
    sum_insured_minor         bigint,
    balance_sum_insured_minor bigint NOT NULL DEFAULT 0,
    room_rent_limit_minor     bigint,
    copay_percent             int,
    waiting_period_flags      text[] NOT NULL DEFAULT ARRAY[]::text[],
    network_hospital          boolean NOT NULL DEFAULT false,
    cashless_allowed          boolean NOT NULL DEFAULT false,
    identity_match_score      numeric(4,3),
    reason_codes              text[] NOT NULL DEFAULT ARRAY[]::text[],
    valid_until               timestamptz NOT NULL,
    sent_at                   timestamptz NOT NULL DEFAULT now(),
    received_at               timestamptz,
    latency_ms                int
);

CREATE INDEX IF NOT EXISTS idx_eligibility_case_latest
    ON eligibility_checks (case_id, received_at DESC NULLS LAST);

-- 3.7 preauth_requests
CREATE TABLE IF NOT EXISTS preauth_requests (
    id                     uuid PRIMARY KEY,
    case_id                uuid NOT NULL REFERENCES verification_cases(id) ON DELETE CASCADE,
    eligibility_check_id   uuid REFERENCES eligibility_checks(id),
    procedure_codes        text[] NOT NULL DEFAULT ARRAY[]::text[],
    diagnosis_codes_enc    bytea,
    estimated_amount_minor bigint NOT NULL,
    expected_stay_days     int NOT NULL DEFAULT 1,
    treating_doctor_reg_no text NOT NULL,
    clinical_summary_enc   bytea,
    document_ids           uuid[] NOT NULL DEFAULT ARRAY[]::uuid[],
    emergency_flag         boolean NOT NULL DEFAULT false,
    status                 text NOT NULL CHECK (status IN ('SENT', 'DECIDED', 'ESCALATED', 'EXPIRED')),
    sent_at                timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_preauth_requests_case
    ON preauth_requests (case_id, sent_at DESC);

-- 3.8 preauth_decisions
CREATE TABLE IF NOT EXISTS preauth_decisions (
    id                    uuid PRIMARY KEY,
    preauth_request_id    uuid NOT NULL REFERENCES preauth_requests(id) ON DELETE CASCADE,
    external_preauth_id   text,
    decision              text NOT NULL CHECK (decision IN ('APPROVED', 'PARTIALLY_APPROVED', 'REJECTED', 'NEEDS_REVIEW')),
    approved_amount_minor bigint,
    valid_from            timestamptz,
    valid_to              timestamptz,
    conditions            jsonb NOT NULL DEFAULT '[]'::jsonb,
    reason_codes          text[] NOT NULL DEFAULT ARRAY[]::text[],
    requested_documents   text[] NOT NULL DEFAULT ARRAY[]::text[],
    decision_source       text NOT NULL CHECK (decision_source IN ('AUTO_RULES', 'HUMAN_REVIEWED')),
    reviewer_ref          text,
    next_action           text NOT NULL DEFAULT 'AWAIT_REVIEW',
    received_at           timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_preauth_decisions_req
    ON preauth_decisions (preauth_request_id, received_at DESC);

-- 3.9 consents
CREATE TABLE IF NOT EXISTS consents (
    id                  uuid PRIMARY KEY,
    case_id             uuid NOT NULL REFERENCES verification_cases(id) ON DELETE CASCADE,
    patient_id          uuid NOT NULL REFERENCES patients(id),
    purpose             text NOT NULL,
    method              text NOT NULL CHECK (method IN ('OTP', 'ESIGN', 'VERBAL_RECORDED', 'EMERGENCY_IMPLIED')),
    evidence_uri        text,
    evidence_hash       bytea NOT NULL,
    captured_by         uuid REFERENCES users(id),
    captured_by_subject text,
    granted_at          timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz,
    revoked_at          timestamptz,
    revoke_reason       text
);

CREATE INDEX IF NOT EXISTS idx_consents_case ON consents (case_id, granted_at DESC);

-- 3.10 case_documents
CREATE TABLE IF NOT EXISTS case_documents (
    id                    uuid PRIMARY KEY,
    case_id               uuid NOT NULL REFERENCES verification_cases(id) ON DELETE CASCADE,
    kind                  text NOT NULL CHECK (kind IN ('POLICY_CARD', 'ID_PROOF', 'ADMISSION_NOTE', 'LAB_REPORT', 'OTHER')),
    object_key            text NOT NULL UNIQUE,
    mime_type             text NOT NULL,
    size_bytes            bigint NOT NULL,
    sha256                bytea NOT NULL,
    extracted_fields_enc  bytea,
    extraction_confidence numeric(4,3),
    uploaded_by           uuid REFERENCES users(id),
    uploaded_by_subject   text,
    uploaded_at           timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_case_documents_case ON case_documents (case_id, uploaded_at DESC);

-- 3.11 escalations
CREATE TABLE IF NOT EXISTS escalations (
    id                    uuid PRIMARY KEY,
    case_id               uuid NOT NULL REFERENCES verification_cases(id) ON DELETE CASCADE,
    reason_code           text NOT NULL,
    severity              text NOT NULL CHECK (severity IN ('LOW', 'MEDIUM', 'HIGH', 'CRITICAL')),
    summary               text NOT NULL,
    what_agent_tried      text[] NOT NULL DEFAULT ARRAY[]::text[],
    recommended_next_step text,
    assigned_to           uuid REFERENCES users(id),
    assignee_name         text,
    status                text NOT NULL CHECK (status IN ('OPEN', 'ACKNOWLEDGED', 'RESOLVED', 'TIMED_OUT')),
    sla_due_at            timestamptz NOT NULL,
    resolution            text,
    resolved_by           uuid REFERENCES users(id),
    resolved_by_subject   text,
    created_at            timestamptz NOT NULL DEFAULT now(),
    resolved_at           timestamptz
);

CREATE INDEX IF NOT EXISTS idx_escalations_case ON escalations (case_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_escalations_open
    ON escalations (status, severity, sla_due_at)
    WHERE status IN ('OPEN', 'ACKNOWLEDGED');

-- 3.12 oncall_rosters & roster_members
CREATE TABLE IF NOT EXISTS oncall_rosters (
    id          uuid PRIMARY KEY,
    hospital_id uuid NOT NULL REFERENCES hospitals(id),
    name        text NOT NULL,
    role        text NOT NULL,
    timezone    text NOT NULL DEFAULT 'Asia/Kolkata',
    quiet_hours jsonb,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

ALTER TABLE oncall_rosters ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation ON oncall_rosters;
CREATE POLICY tenant_isolation ON oncall_rosters
    USING (hospital_id = NULLIF(current_setting('app.tenant', true), '')::uuid);

CREATE TABLE IF NOT EXISTS roster_members (
    id             uuid PRIMARY KEY,
    roster_id      uuid NOT NULL REFERENCES oncall_rosters(id) ON DELETE CASCADE,
    user_id        text NOT NULL,
    full_name      text,
    priority       int NOT NULL DEFAULT 1,
    shift_start    text NOT NULL,
    shift_end      text NOT NULL,
    channels       text[] NOT NULL DEFAULT ARRAY[]::text[],
    backup_contact text
);

-- 3.13 notifications
CREATE TABLE IF NOT EXISTS notifications (
    id              uuid PRIMARY KEY,
    escalation_id   uuid NOT NULL REFERENCES escalations(id) ON DELETE CASCADE,
    user_id         uuid REFERENCES users(id),
    channel         text NOT NULL CHECK (channel IN ('PUSH', 'SMS', 'WHATSAPP', 'EMAIL', 'CALL')),
    status          text NOT NULL CHECK (status IN ('QUEUED', 'SENT', 'DELIVERED', 'READ', 'FAILED')),
    attempt         int NOT NULL DEFAULT 0,
    sent_at         timestamptz,
    acknowledged_at timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now()
);

-- 3.15 case_events
CREATE TABLE IF NOT EXISTS case_events (
    id           uuid PRIMARY KEY,
    case_id      uuid NOT NULL REFERENCES verification_cases(id) ON DELETE CASCADE,
    from_state   text,
    to_state     text NOT NULL,
    actor_type   text NOT NULL,
    actor_id     text,
    direction    text,
    message_type text,
    status       text,
    summary      text,
    detail       jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_at   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_case_events_case ON case_events (case_id, created_at ASC);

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

CREATE INDEX IF NOT EXISTS idx_audit_log_entity ON audit_log (entity_type, entity_id, occurred_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_log_action ON audit_log (action, occurred_at DESC);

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

CREATE INDEX IF NOT EXISTS idx_idempotency_expires ON idempotency_keys (expires_at);

CREATE TABLE IF NOT EXISTS outbox_events (
    id           uuid PRIMARY KEY,
    subject      text NOT NULL,
    payload      jsonb NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_outbox_unpublished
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
