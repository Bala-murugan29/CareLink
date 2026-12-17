-- Optional local development seed for carelink_hospital (non-secret metadata only).
-- Uses fixed UUIDs matching backend/.env.example DEFAULT_HOSPITAL_ID.

INSERT INTO hospitals (id, name, registration_no, network_code, timezone, status)
VALUES (
    '0193f2a4-0000-7000-8000-000000000001',
    'City Care General Hospital',
    'REG-MH-2026-00412',
    'NET-CITYCARE-01',
    'Asia/Kolkata',
    'ACTIVE'
)
ON CONFLICT (id) DO NOTHING;

INSERT INTO insurer_partners (id, name, agent_endpoint, http_endpoint, agent_id, public_key_id, supports_versions, health_status, is_active)
VALUES (
    '0193f2a4-0000-7000-8000-000000000101',
    'CareShield Health Insurance (Dev)',
    'http://insurance-agent:50052',
    'http://insurance-agent:8082',
    'ins_001',
    'ins-k1',
    ARRAY['1.0']::text[],
    'UP',
    true
)
ON CONFLICT (agent_id) DO NOTHING;

INSERT INTO settings (key, value, updated_by)
VALUES (
    'escalation_policy',
    '[
      {
        "rule_id": "esc_high_value",
        "version": 1,
        "name": "High value non-emergency pre-auth",
        "when": {
          "all": [
            { "field": "preauth.estimated_amount_minor", "op": ">", "value": 50000000 },
            { "field": "urgency", "op": "!=", "value": "EMERGENCY" }
          ]
        },
        "action": {
          "route_to": "BILLING_EXEC",
          "severity": "HIGH",
          "sla_minutes": 30,
          "channels": ["PUSH", "SMS"],
          "respect_quiet_hours": false
        }
      },
      {
        "rule_id": "esc_identity_mismatch",
        "version": 1,
        "name": "Identity mismatch alert",
        "when": {
          "all": [
            { "field": "eligibility.status", "op": "==", "value": "IDENTITY_MISMATCH" }
          ]
        },
        "action": {
          "route_to": "BILLING_EXEC",
          "severity": "HIGH",
          "sla_minutes": 15,
          "channels": ["PUSH", "WHATSAPP"],
          "respect_quiet_hours": false
        }
      }
    ]'::jsonb,
    'system:seed'
)
ON CONFLICT (key) DO NOTHING;
