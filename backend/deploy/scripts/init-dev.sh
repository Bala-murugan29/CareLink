#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
ENV_FILE="${BACKEND_DIR}/.env"

if [[ -f "${ENV_FILE}" && "${1:-}" != "--force" ]]; then
  echo "Refusing to overwrite existing ${ENV_FILE}. Pass --force to regenerate." >&2
  exit 1
fi

if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is required to generate local keys and credentials." >&2
  exit 1
fi

gen_ed25519() {
  local tmp_der
  tmp_der="$(mktemp)"
  trap 'rm -f "${tmp_der}"' RETURN
  openssl genpkey -algorithm ED25519 -outform DER -out "${tmp_der}" 2>/dev/null
  # RFC 8410 Ed25519 PKCS#8 DER ends with the 32-byte raw seed; SPKI DER ends with the 32-byte public key.
  local priv_b64 pub_b64
  priv_b64="$(tail -c 32 "${tmp_der}" | openssl base64 -A)"
  pub_b64="$(openssl pkey -inform DER -in "${tmp_der}" -pubout -outform DER 2>/dev/null | tail -c 32 | openssl base64 -A)"
  printf '%s %s\n' "${priv_b64}" "${pub_b64}"
}

# Hex strings are URL-safe inside postgres:// connection URLs.
PG_PASS="$(openssl rand -hex 24)"
MINIO_PASS="$(openssl rand -hex 24)"
ENC_KEY="$(openssl rand -base64 32 | tr -d '\n')"
BLIND_KEY="$(openssl rand -base64 32 | tr -d '\n')"

read -r HOSP_PRIV HOSP_PUB < <(gen_ed25519)
read -r INS_PRIV INS_PUB < <(gen_ed25519)

umask 077
cat > "${ENV_FILE}" <<EOF
# Generated for local development by deploy/scripts/init-dev.sh. Never commit this file.
APP_ENV=development
LOG_FORMAT=json
RUST_LOG=info,carelink=debug,hospital_agent=debug,insurance_agent=debug

AUTH_MODE=dev
OIDC_ISSUER=
OIDC_AUDIENCE=
OIDC_JWKS_URL=

ALLOWED_ORIGINS=http://localhost:3000,http://127.0.0.1:3000

POSTGRES_USER=carelink
POSTGRES_PASSWORD=${PG_PASS}
MINIO_ROOT_USER=carelink-minio
MINIO_ROOT_PASSWORD=${MINIO_PASS}

HOSPITAL_DATABASE_URL=postgres://carelink:${PG_PASS}@127.0.0.1:5432/carelink_hospital
INSURER_DATABASE_URL=postgres://carelink:${PG_PASS}@127.0.0.1:5432/carelink_insurer
DB_MAX_CONNECTIONS=16
REDIS_URL=redis://127.0.0.1:6379
NATS_URL=nats://127.0.0.1:4222
UPLOAD_DIR=/tmp/carelink-uploads

FIELD_ENCRYPTION_KEY_ID=kms-v1
FIELD_ENCRYPTION_KEY_B64=${ENC_KEY}
BLIND_INDEX_KEY_B64=${BLIND_KEY}

DEFAULT_HOSPITAL_ID=0193f2a4-0000-7000-8000-000000000001
HOSPITAL_HTTP_BIND=0.0.0.0:8081
HOSPITAL_GRPC_BIND=0.0.0.0:50051
HOSPITAL_AGENT_ID=hosp_001
HOSPITAL_KEY_ID=hosp-k1
HOSPITAL_SIGNING_KEY_B64=${HOSP_PRIV}

INSURER_HTTP_BIND=0.0.0.0:8082
INSURER_GRPC_BIND=0.0.0.0:50052
INSURER_AGENT_ID=ins_001
INSURER_KEY_ID=ins-k1
INSURER_SIGNING_KEY_B64=${INS_PRIV}

DEFAULT_INSURER_AGENT_ID=ins_001
DEFAULT_INSURER_KEY_ID=ins-k1
DEFAULT_INSURER_PUBLIC_KEY_PEM=${INS_PUB}
DEFAULT_HOSPITAL_AGENT_ID=hosp_001
DEFAULT_HOSPITAL_KEY_ID=hosp-k1
DEFAULT_HOSPITAL_PUBLIC_KEY_PEM=${HOSP_PUB}

A2A_TRANSPORT_MODE=dual
A2A_CLOCK_SKEW_MS=60000
ELIGIBILITY_CACHE_TTL_SECS=900

PAS_ADAPTER=mock
PAS_BASE_URL=
PAS_API_TOKEN=

OCR_ENDPOINT_URL=
OCR_API_TOKEN=
HIS_FHIR_BASE_URL=
HIS_FHIR_TOKEN=

HOSPITAL_MTLS_CERT_PATH=
HOSPITAL_MTLS_KEY_PATH=
HOSPITAL_MTLS_PEER_DOMAIN=
INSURER_MTLS_CERT_PATH=
INSURER_MTLS_KEY_PATH=
INSURER_MTLS_PEER_DOMAIN=
MTLS_CA_PATH=
EOF

chmod 600 "${ENV_FILE}"
echo "Wrote fresh local development configuration to ${ENV_FILE} (mode 600)."
