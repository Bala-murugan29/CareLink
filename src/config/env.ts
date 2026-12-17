export const ENV = {
  hospitalApiBaseUrl: (import.meta.env.VITE_HOSPITAL_API_BASE_URL as string | undefined)?.replace(/\/+$/, '') || '/api/v1',
  insurerApiBaseUrl: (import.meta.env.VITE_INSURER_API_BASE_URL as string | undefined)?.replace(/\/+$/, '') || '/api/v1/insurer',
  hospitalWsUrl: (import.meta.env.VITE_HOSPITAL_WS_URL as string | undefined)?.trim() || '',
  oidcAuthorizeUrl: (import.meta.env.VITE_OIDC_AUTHORIZE_URL as string | undefined)?.trim() || '',
  oidcClientId: (import.meta.env.VITE_OIDC_CLIENT_ID as string | undefined)?.trim() || '',
  oidcRedirectUri: (import.meta.env.VITE_OIDC_REDIRECT_URI as string | undefined)?.trim() || '',
  oncallConfirmThresholdMinor: Number(import.meta.env.VITE_ONCALL_CONFIRM_THRESHOLD_MINOR || 10000000),
} as const;

export function resolveHospitalWsUrl(caseId?: string): string {
  let base = ENV.hospitalWsUrl;
  if (!base && typeof window !== 'undefined') {
    const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    if (ENV.hospitalApiBaseUrl.startsWith('http://') || ENV.hospitalApiBaseUrl.startsWith('https://')) {
      base = `${ENV.hospitalApiBaseUrl.replace(/^http/, 'ws')}/ws`;
    } else {
      base = `${protocol}//${window.location.host}${ENV.hospitalApiBaseUrl}/ws`;
    }
  }
  if (!base) return '';
  return caseId ? `${base}?case=${encodeURIComponent(caseId)}` : base;
}

export interface EndpointContract {
  id: string;
  service: 'hospital' | 'insurer' | 'patient_ext';
  method: 'GET' | 'POST' | 'PUT' | 'WS';
  path: string;
  purpose: string;
  roles: string;
  requiresIdempotency: boolean;
  pingable?: boolean;
  note?: string;
}

export const ENDPOINT_CONTRACTS: EndpointContract[] = [
  // Hospital Agent REST API (16 endpoints from Backend Schema v1.0)
  { id: 'h-cases-create', service: 'hospital', method: 'POST', path: '/cases', purpose: 'Create a verification case and start verification', roles: 'Clerk, Billing', requiresIdempotency: true },
  { id: 'h-cases-list', service: 'hospital', method: 'GET', path: '/cases', purpose: 'List cases (filters: status, date, urgency, assignee)', roles: 'All', requiresIdempotency: false, pingable: true },
  { id: 'h-cases-get', service: 'hospital', method: 'GET', path: '/cases/{case_id}', purpose: 'Case detail with timeline', roles: 'All', requiresIdempotency: false },
  { id: 'h-cases-consent', service: 'hospital', method: 'POST', path: '/cases/{case_id}/consent', purpose: 'Record patient consent', roles: 'Clerk', requiresIdempotency: true },
  { id: 'h-cases-verify', service: 'hospital', method: 'POST', path: '/cases/{case_id}/verify', purpose: 'Re-run eligibility check', roles: 'Clerk, Billing', requiresIdempotency: true },
  { id: 'h-cases-preauth', service: 'hospital', method: 'POST', path: '/cases/{case_id}/preauth', purpose: 'Submit a pre-authorization request', roles: 'Billing', requiresIdempotency: true },
  { id: 'h-cases-docs', service: 'hospital', method: 'POST', path: '/cases/{case_id}/documents', purpose: 'Upload a supporting document (multipart)', roles: 'Clerk, Billing', requiresIdempotency: true },
  { id: 'h-cases-override', service: 'hospital', method: 'POST', path: '/cases/{case_id}/override', purpose: 'Proceed under emergency protocol (reason required)', roles: 'Billing, Admin', requiresIdempotency: true },
  { id: 'h-esc-resolve', service: 'hospital', method: 'POST', path: '/cases/{case_id}/escalations/{id}/resolve', purpose: 'Record human escalation resolution', roles: 'Billing', requiresIdempotency: true },
  { id: 'h-cases-audit', service: 'hospital', method: 'GET', path: '/cases/{case_id}/audit', purpose: 'Case audit trail (append-only)', roles: 'Auditor, Admin', requiresIdempotency: false },
  { id: 'h-scan-card', service: 'hospital', method: 'POST', path: '/scan/policy-card', purpose: 'Upload card image; returns extracted fields', roles: 'Clerk', requiresIdempotency: true },
  { id: 'h-insurers', service: 'hospital', method: 'GET', path: '/insurers', purpose: 'Configured insurer partners and health status', roles: 'All', requiresIdempotency: false, pingable: true },
  { id: 'h-dashboard', service: 'hospital', method: 'GET', path: '/dashboard/summary', purpose: 'KPIs: counts, latency, auto-resolve rate', roles: 'Billing, Admin', requiresIdempotency: false, pingable: true },
  { id: 'h-esc-policy', service: 'hospital', method: 'GET', path: '/settings/escalation-policy', purpose: 'Read/update (PUT) escalation rules and policy', roles: 'Admin', requiresIdempotency: false, pingable: true },
  { id: 'h-rosters', service: 'hospital', method: 'GET', path: '/oncall/rosters', purpose: 'Read/create (POST) on-call roster schedules', roles: 'Admin', requiresIdempotency: false, pingable: true },
  { id: 'h-ws', service: 'hospital', method: 'WS', path: '/ws', purpose: 'WebSocket stream for live case updates', roles: 'All', requiresIdempotency: false },

  // Patient portal extensions (flagged for backend alignment)
  { id: 'p-revoke', service: 'patient_ext', method: 'POST', path: '/cases/{case_id}/consent/revoke', purpose: 'Revoke active patient consent where permitted', roles: 'Patient', requiresIdempotency: true, note: 'Confirm or alias to patient portal gateway' },
  { id: 'p-access', service: 'patient_ext', method: 'GET', path: '/cases/{case_id}/access-history', purpose: 'Patient-scoped data access history', roles: 'Patient', requiresIdempotency: false, note: 'Confirm or alias to patient portal gateway' },
  { id: 'p-reveal', service: 'patient_ext', method: 'POST', path: '/cases/{case_id}/reveal', purpose: 'Audit-log explicit unmask of sensitive field with reason', roles: 'Staff', requiresIdempotency: true, note: 'Optional audit hook per UI/UX §12' },

  // Insurer Agent REST API (13 endpoints from Backend Schema v1.0)
  { id: 'i-reviews-list', service: 'insurer', method: 'GET', path: '/reviews', purpose: 'Queue of NEEDS_REVIEW cases (priority sorted)', roles: 'Claims Officer, Admin', requiresIdempotency: false, pingable: true },
  { id: 'i-reviews-get', service: 'insurer', method: 'GET', path: '/reviews/{review_id}', purpose: 'Full review context, rule trace, and risk signals', roles: 'Claims Officer, Admin', requiresIdempotency: false },
  { id: 'i-reviews-decide', service: 'insurer', method: 'POST', path: '/reviews/{review_id}/decision', purpose: 'Approve, reject, partially approve, or request info', roles: 'Claims Officer', requiresIdempotency: true },
  { id: 'i-hospitals', service: 'insurer', method: 'GET', path: '/hospitals', purpose: 'Read/register (POST) network hospital registry', roles: 'Admin', requiresIdempotency: false, pingable: true },
  { id: 'i-hospitals-status', service: 'insurer', method: 'PUT', path: '/hospitals/{hospital_id}/status', purpose: 'Suspend or activate a hospital', roles: 'Admin', requiresIdempotency: false },
  { id: 'i-hospitals-keys', service: 'insurer', method: 'POST', path: '/hospitals/{hospital_id}/keys', purpose: 'Register or rotate a hospital public key', roles: 'Admin', requiresIdempotency: true },
  { id: 'i-rules', service: 'insurer', method: 'GET', path: '/rules', purpose: 'Read/create (POST) coverage and pre-auth rule sets', roles: 'Admin', requiresIdempotency: false, pingable: true },
  { id: 'i-rules-versions', service: 'insurer', method: 'POST', path: '/rules/{rule_id}/versions', purpose: 'Publish a new rule version (maker-checker)', roles: 'Admin', requiresIdempotency: true },
  { id: 'i-rules-sim', service: 'insurer', method: 'POST', path: '/rules/simulate', purpose: 'Dry-run rules against a sample case', roles: 'Admin, Claims', requiresIdempotency: true },
  { id: 'i-thresholds', service: 'insurer', method: 'GET', path: '/thresholds', purpose: 'Read/update (PUT) auto-approval limits', roles: 'Admin', requiresIdempotency: false, pingable: true },
  { id: 'i-flags', service: 'insurer', method: 'GET', path: '/flags', purpose: 'Fraud and anomaly flags queue', roles: 'Risk Analyst, Admin', requiresIdempotency: false, pingable: true },
  { id: 'i-audit', service: 'insurer', method: 'GET', path: '/audit/messages', purpose: 'Search A2A message log and audit entries', roles: 'Auditor, Admin', requiresIdempotency: false, pingable: true },
  { id: 'i-metrics', service: 'insurer', method: 'GET', path: '/metrics/summary', purpose: 'Operations KPIs and series', roles: 'All Insurer', requiresIdempotency: false, pingable: true },
];
