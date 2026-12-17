# CareLink Agents — Rust Backend

Standalone Cargo workspace implementing the **Hospital Agent** and **Insurance Agent** described in the CareLink Agents PRD, TRD, Backend Schema, and Database Schema.

## Workspace Layout

```text
backend/
├── Cargo.toml
├── rust-toolchain.toml
├── docker-compose.yml
├── .env.example
├── crates/
│   ├── carelink-proto/      # carelink.a2a.v1 protobuf & Tonic stubs (vendored protoc)
│   ├── carelink-types/      # shared enums, models, error codes, A2A JSON envelopes, PHI masking
│   ├── carelink-crypto/     # Ed25519 envelope signing, AES-256-GCM field crypto, HMAC blind indexes, audit hashing
│   ├── carelink-telemetry/  # JSON tracing, Prometheus metrics, X-Request-Id middleware
│   └── carelink-core/       # config, OIDC/dev auth, CORS, outbound URL validation, audit, idempotency, rules, storage
├── adapters/
│   ├── insurer-pas-mock/    # deterministic mock PAS for local dev/test (refused in production)
│   ├── insurer-pas-generic/ # generic REST PAS adapter template
│   └── his-fhir/            # HL7 FHIR R4 write-back adapter template
├── services/
│   ├── hospital-agent/      # REST/WS API (:8081) + gRPC A2A server (:50051)
│   └── insurance-agent/     # Admin/Review REST API (:8082) + gRPC A2A server (:50052)
├── migrations/
│   ├── hospital/            # sqlx migrations for carelink_hospital
│   ├── insurer/             # sqlx migrations for carelink_insurer
│   ├── seed_hospital_dev.sql
│   └── seed_insurer_dev.sql
└── deploy/
    ├── Dockerfile.hospital
    ├── Dockerfile.insurer
    ├── postgres/init-dbs.sql
    └── scripts/
        ├── init-dev.sh
        ├── seed-dev.sh
        └── gen-dev-certs.sh
```

## Quick Start (Docker Compose)

1. Generate a gitignored `backend/.env` with fresh random passwords, AES/HMAC keys, and Ed25519 agent keypairs (`AUTH_MODE=dev` is enabled for local development only):

   ```bash
   cd backend
   ./deploy/scripts/init-dev.sh
   ```

2. Build and start PostgreSQL 16, Redis 7, NATS JetStream, MinIO, `hospital-agent`, and `insurance-agent` (both services apply their `sqlx` migrations automatically on startup):

   ```bash
   docker compose up -d --build
   ```

3. Optional: load the sample non-secret dev metadata (default hospital, partner link, plans, thresholds, baseline auto-approval rule) and restart both agents so their bootstrapped Ed25519 public keys are linked:

   ```bash
   ./deploy/scripts/seed-dev.sh
   ```

4. From the repository root, start the frontend (`npm run dev`). Vite automatically proxies:
   - `/api/v1/insurer/*` → `http://127.0.0.1:8082/api/v1/*` (override via `INSURER_API_TARGET`)
   - `/api/v1/ws` → `ws://127.0.0.1:8081/api/v1/ws`
   - `/api/v1/*` → `http://127.0.0.1:8081/api/v1/*` (override via `HOSPITAL_API_TARGET`)

   When the frontend is in Review Mode, it forwards `X-Dev-Role` and `X-Dev-Subject`, which the backend honors only when `AUTH_MODE=dev` (and refuses to start in that mode when `APP_ENV=production`).

## Mock PAS Policy Scenarios (`PAS_ADAPTER=mock`)

| Policy Number / Prefix | Outcome |
| --- | --- |
| `POL123456789` / `POL-ACTIVE-*` | `ACTIVE`, Gold plan, `PAID`, Rs 4,50,000 balance |
| `POL-GRACE-*` | `GRACE_PERIOD`, Silver plan |
| `POL-LAPSED-*` | `LAPSED`, Silver plan |
| `POL-PENDING-*` | `PENDING_APPROVAL` |
| `POL-HIGH-*` | `ACTIVE`, Platinum plan, Rs 15,00,000 balance |
| `POL-WAIT-*` | `ACTIVE` with waiting-period flags |
| `POL-MISMATCH-001` | `IDENTITY_MISMATCH` |
| `POL-NOTFOUND-*` | `NOT_FOUND` |
| `POL-DOWN-*` | `UPSTREAM_UNAVAILABLE` (503) |

## Smoke Checks & Tests

```bash
# Health endpoints
curl -fsS http://127.0.0.1:8081/healthz
curl -fsS http://127.0.0.1:8082/healthz

# List configured insurer partners (requires AUTH_MODE=dev locally)
curl -fsS -H "X-Dev-Role: HOSPITAL_ADMIN" -H "X-Dev-Subject: dev:admin" \
  http://127.0.0.1:8081/api/v1/insurers

# Run Rust unit tests & checks (requires Rust toolchain 1.82+)
cd backend
cargo test
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Production Notes

- Set `APP_ENV=production` and `AUTH_MODE=oidc` with `OIDC_ISSUER`, `OIDC_AUDIENCE`, and `OIDC_JWKS_URL`. Both services exit immediately if `AUTH_MODE=dev` or `PAS_ADAPTER=mock` is set in production.
- Provision **separate** KMS-backed `FIELD_ENCRYPTION_KEY_B64` and `BLIND_INDEX_KEY_B64` values for Hospital Agent and Insurance Agent, plus separate PostgreSQL credentials and TLS-encrypted DB connections.
- Enable gRPC mTLS by setting `MTLS_CERT_PATH`, `MTLS_KEY_PATH`, `MTLS_CA_PATH`, and `MTLS_PEER_DOMAIN` (use `./deploy/scripts/gen-dev-certs.sh` only for local testing).
- High-volume tables (`a2a_messages`, `audit_log`, `case_events`) use timestamp indexes and append-only triggers; configure `pg_partman` monthly partitioning and WORM archive export in production PostgreSQL deployments.
