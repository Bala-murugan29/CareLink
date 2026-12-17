#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
CERT_DIR="${BACKEND_DIR}/deploy/certs"

mkdir -p "${CERT_DIR}"
chmod 700 "${CERT_DIR}"

if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is required to generate local mTLS certificates." >&2
  exit 1
fi

# Local development CA (ECDSA P-256)
openssl ecparam -name prime256v1 -genkey -noout -out "${CERT_DIR}/ca.key"
openssl req -x509 -new -nodes -key "${CERT_DIR}/ca.key" -sha256 -days 365 \
  -subj "/CN=CareLink Local Dev CA" \
  -out "${CERT_DIR}/ca.crt"

gen_leaf() {
  local name="$1"
  local san="$2"
  local ext_file
  ext_file="$(mktemp)"
  cat > "${ext_file}" <<EOF
basicConstraints=CA:FALSE
keyUsage=digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth,clientAuth
subjectAltName=${san}
EOF
  openssl ecparam -name prime256v1 -genkey -noout -out "${CERT_DIR}/${name}.key"
  openssl req -new -key "${CERT_DIR}/${name}.key" -subj "/CN=${name}" -out "${CERT_DIR}/${name}.csr"
  openssl x509 -req -in "${CERT_DIR}/${name}.csr" -CA "${CERT_DIR}/ca.crt" -CAkey "${CERT_DIR}/ca.key" \
    -CAcreateserial -out "${CERT_DIR}/${name}.crt" -days 90 -sha256 -extfile "${ext_file}"
  rm -f "${CERT_DIR}/${name}.csr" "${ext_file}"
  chmod 600 "${CERT_DIR}/${name}.key"
}

gen_leaf "hospital-agent" "DNS:hospital-agent,DNS:localhost,IP:127.0.0.1"
gen_leaf "insurance-agent" "DNS:insurance-agent,DNS:localhost,IP:127.0.0.1"
chmod 600 "${CERT_DIR}/ca.key"

echo "Generated local mTLS certificates in ${CERT_DIR} (gitignored)."
echo "Mount ${CERT_DIR} into the agent containers and set MTLS_* paths in backend/.env to enable gRPC mTLS."
