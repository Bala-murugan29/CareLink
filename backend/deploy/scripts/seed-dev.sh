#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"

if [[ ! -f "${BACKEND_DIR}/.env" ]]; then
  echo "Missing ${BACKEND_DIR}/.env. Run ./deploy/scripts/init-dev.sh first." >&2
  exit 1
fi

set -a
# shellcheck disable=SC1091
source "${BACKEND_DIR}/.env"
set +a

PG_USER="${POSTGRES_USER:-carelink}"

cd "${BACKEND_DIR}"
echo "Seeding carelink_hospital..."
docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -U "${PG_USER}" -d carelink_hospital < migrations/seed_hospital_dev.sql

echo "Seeding carelink_insurer..."
docker compose exec -T postgres psql -v ON_ERROR_STOP=1 -U "${PG_USER}" -d carelink_insurer < migrations/seed_insurer_dev.sql

echo "Restarting agents to register bootstrapped Ed25519 partner public keys..."
docker compose restart hospital-agent insurance-agent
echo "Done."
