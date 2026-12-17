-- Optional local development seed for carelink_insurer (non-secret metadata only).
-- Policy lookups use the Mock PAS adapter by default (PAS_ADAPTER=mock):
--   POL123456789 (ACTIVE, Gold, Rs 4.5L balance)
--   POL-GRACE-001 (GRACE_PERIOD, Silver)
--   POL-LAPSED-001 (LAPSED, Silver)
--   POL-PENDING-001 (PENDING_APPROVAL)
--   POL-HIGH-001 (ACTIVE, Platinum, Rs 15L balance)
--   POL-WAIT-001 (ACTIVE, waiting period flags)
--   POL-MISMATCH-001 (IDENTITY_MISMATCH)
--   POL-NOTFOUND-001 (NOT_FOUND)
--   POL-DOWN-001 (UPSTREAM_UNAVAILABLE)

INSERT INTO hospital_registry (id, hospital_code, name, registration_no, agent_id, agent_endpoint, http_endpoint, network_status, cashless_enabled)
VALUES (
    '0193f2a4-0000-7000-8000-000000000001',
    'NET-CITYCARE-01',
    'City Care General Hospital',
    'REG-MH-2026-00412',
    'hosp_001',
    'http://hospital-agent:50051',
    'http://hospital-agent:8081',
    'IN_NETWORK',
    true
)
ON CONFLICT (agent_id) DO NOTHING;

INSERT INTO plans (id, code, name, coverage_terms, exclusions, waiting_periods)
VALUES
    ('0193f2a4-0000-7000-8000-000000000201', 'SILVER', 'CareShield Silver', '{"room_rent_limit_minor": 300000, "copay_percent": 15}'::jsonb, '["COSMETIC"]'::jsonb, '{"initial_days": 30, "ped_months": 36}'::jsonb),
    ('0193f2a4-0000-7000-8000-000000000202', 'GOLD', 'CareShield Gold', '{"room_rent_limit_minor": 500000, "copay_percent": 10}'::jsonb, '["COSMETIC"]'::jsonb, '{"initial_days": 30, "ped_months": 24}'::jsonb),
    ('0193f2a4-0000-7000-8000-000000000203', 'PLATINUM', 'CareShield Platinum', '{"copay_percent": 0}'::jsonb, '[]'::jsonb, '{"initial_days": 15, "ped_months": 12}'::jsonb)
ON CONFLICT (code) DO NOTHING;

INSERT INTO thresholds (id, plan_id, plan_name, service_category, urgency, auto_approve_limit_minor, risk_score_max)
VALUES
    ('0193f2a4-0000-7000-8000-000000000301', 'SILVER', 'CareShield Silver', 'INPATIENT', 'PLANNED', 10000000, 0.250),
    ('0193f2a4-0000-7000-8000-000000000302', 'GOLD', 'CareShield Gold', 'INPATIENT', 'PLANNED', 25000000, 0.300),
    ('0193f2a4-0000-7000-8000-000000000303', 'GOLD', 'CareShield Gold', 'EMERGENCY', 'EMERGENCY', 35000000, 0.350),
    ('0193f2a4-0000-7000-8000-000000000304', 'GOLD', 'CareShield Gold', 'INPATIENT', 'EMERGENCY', 30000000, 0.300),
    ('0193f2a4-0000-7000-8000-000000000305', 'PLATINUM', 'CareShield Platinum', 'INPATIENT', 'PLANNED', 50000000, 0.300),
    ('0193f2a4-0000-7000-8000-000000000306', 'PLATINUM', 'CareShield Platinum', 'INPATIENT', 'EMERGENCY', 75000000, 0.350)
ON CONFLICT (id) DO NOTHING;

INSERT INTO rule_sets (id, slug, name, kind, is_active)
VALUES (
    '0193f2a4-0000-7000-8000-000000000401',
    'auto_approve_standard',
    'Standard Inpatient Auto-Approval',
    'PREAUTH',
    true
)
ON CONFLICT (slug) DO NOTHING;

INSERT INTO rule_versions (id, rule_set_id, version, definition, status, created_by, approved_by, approval_note, effective_from)
VALUES (
    '0193f2a4-0000-7000-8000-000000000402',
    '0193f2a4-0000-7000-8000-000000000401',
    1,
    '{
      "rule_id": "auto_approve_standard",
      "applies_to": { "plans": ["GOLD", "SILVER", "PLATINUM"], "service_category": ["INPATIENT", "DAYCARE", "EMERGENCY", "ICU"] },
      "conditions": [
        "eligibility.status == '\''ACTIVE'\''",
        "eligibility.premium_status == '\''PAID'\''",
        "hospital.network == true",
        "request.estimated_amount_minor <= thresholds.auto_limit",
        "risk.score < 0.30"
      ],
      "outcome": { "decision": "APPROVED", "validity_hours": 72, "else": "NEEDS_REVIEW" }
    }'::jsonb,
    'ACTIVE',
    'system:maker',
    'system:checker',
    'Initial baseline dev rule',
    now()
)
ON CONFLICT (rule_set_id, version) DO NOTHING;
