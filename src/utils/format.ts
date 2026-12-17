import type { BackendErrorCode } from '../types/domain';

export function generateUuid(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    const v = c === 'x' ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

/**
 * Formats integer minor units (paise) into Indian numbering format (e.g. Rs 4,50,000).
 * Shows paise only when non-zero.
 */
export function formatInrMinor(minorUnits: number | null | undefined, compact = false): string {
  if (minorUnits === null || minorUnits === undefined || Number.isNaN(minorUnits)) {
    return '—';
  }
  const rupees = minorUnits / 100;
  if (compact && Math.abs(rupees) >= 100000) {
    const lakhs = rupees / 100000;
    return `Rs ${lakhs % 1 === 0 ? lakhs.toFixed(0) : lakhs.toFixed(1)} L`;
  }
  const hasPaise = Math.round(minorUnits) % 100 !== 0;
  const formatted = new Intl.NumberFormat('en-IN', {
    minimumFractionDigits: hasPaise ? 2 : 0,
    maximumFractionDigits: hasPaise ? 2 : 0,
  }).format(rupees);
  return `Rs ${formatted}`;
}

export function parseInrToMinor(input: string): number | null {
  const cleaned = input.replace(/[^0-9.]/g, '');
  if (!cleaned) return null;
  const num = Number(cleaned);
  if (Number.isNaN(num) || num < 0) return null;
  return Math.round(num * 100);
}

export function formatDateTimeIst(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat('en-IN', {
    timeZone: 'Asia/Kolkata',
    day: '2-digit',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: true,
  }).format(d);
}

export function formatTimeIst(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat('en-IN', {
    timeZone: 'Asia/Kolkata',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: true,
  }).format(d);
}

export function formatDateIst(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat('en-IN', {
    timeZone: 'Asia/Kolkata',
    day: '2-digit',
    month: 'short',
    year: 'numeric',
  }).format(d);
}

export function formatElapsed(fromIso: string, nowMs: number): string {
  const start = new Date(fromIso).getTime();
  if (Number.isNaN(start)) return '—';
  const diffSec = Math.max(0, Math.floor((nowMs - start) / 1000));
  if (diffSec < 60) return `${diffSec}s`;
  const mins = Math.floor(diffSec / 60);
  const secs = diffSec % 60;
  if (mins < 60) return `${mins}m ${secs}s`;
  const hrs = Math.floor(mins / 60);
  return `${hrs}h ${mins % 60}m`;
}

export function getSlaInfo(dueIso: string, nowMs: number): { label: string; state: 'ok' | 'warn' | 'breached' } {
  const due = new Date(dueIso).getTime();
  if (Number.isNaN(due)) return { label: '—', state: 'ok' };
  const diffSec = Math.floor((due - nowMs) / 1000);
  if (diffSec <= 0) {
    const overMin = Math.floor(Math.abs(diffSec) / 60);
    return { label: overMin > 0 ? `Overdue ${overMin}m` : 'Overdue', state: 'breached' };
  }
  const mins = Math.floor(diffSec / 60);
  const secs = diffSec % 60;
  if (mins >= 60) {
    const hrs = Math.floor(mins / 60);
    return { label: `${hrs}h ${mins % 60}m left`, state: 'ok' };
  }
  const label = mins >= 5 ? `${mins} min left` : `${mins}m ${secs.toString().padStart(2, '0')}s left`;
  return { label, state: mins <= 10 ? 'warn' : 'ok' };
}

export function maskPolicyNumber(val: string | null | undefined): string {
  if (!val) return '—';
  if (val.includes('*') || val.length <= 4) return val;
  if (val.length <= 7) return `${val.slice(0, 2)}***${val.slice(-2)}`;
  return `${val.slice(0, 5)}${'*'.repeat(Math.min(6, val.length - 7))}${val.slice(-2)}`;
}

export function maskPatientName(val: string | null | undefined): string {
  if (!val) return '—';
  if (val.includes('*')) return val;
  const parts = val.trim().split(/\s+/);
  if (parts.length === 1) return `${parts[0][0]}****`;
  const first = parts[0].length <= 2 ? parts[0] : `${parts[0][0]}.`;
  const last = parts[parts.length - 1];
  return `${first} ${last[0]}****`;
}

export function maskPhone(val: string | null | undefined): string {
  if (!val) return '—';
  const digits = val.replace(/\D/g, '');
  if (digits.length <= 4) return val;
  return `••••••${digits.slice(-4)}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function getInitials(name: string | null | undefined): string {
  if (!name) return '—';
  const parts = name.trim().replace(/\./g, '').split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '—';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return `${parts[0][0]}${parts[parts.length - 1][0]}`.toUpperCase();
}

const REASON_LABELS: Record<string, string> = {
  POLICY_ACTIVE: 'Policy is active and within its validity dates.',
  PREMIUM_PAID: 'Latest premium payment is recorded as paid.',
  PREMIUM_UNPAID: 'Latest premium payment is unpaid or overdue.',
  GRACE_PERIOD: 'Policy is currently in its renewal grace period.',
  POLICY_LAPSED: 'Policy lapsed after the grace period ended.',
  POLICY_INACTIVE: 'Policy is currently marked inactive by the insurer.',
  POLICY_NOT_FOUND: 'No matching policy was found for the submitted identifier.',
  IDENTITY_MISMATCH: 'Patient name or date of birth did not closely match the policy record.',
  PRE_EXISTING_ACTIVE: 'A pre-existing disease waiting period is still active.',
  INITIAL_30_DAYS: 'The initial 30-day waiting period applies to non-accident admissions.',
  SPECIFIC_DISEASE_WAIT: 'A specific-procedure waiting period applies under this plan.',
  OUT_OF_NETWORK: 'This hospital is outside the insurer cashless network.',
  ABOVE_AUTO_LIMIT: 'Estimated cost exceeds the automatic approval threshold; human review is required.',
  HIGH_VALUE: 'Estimated amount requires claims officer review.',
  INSURER_UNREACHABLE: 'The insurer agent could not be reached within the retry window.',
  CONSENT_MISSING: 'Valid patient consent is required before sharing clinical details.',
  ROOM_RENT_CAP: 'Room rent cap applies as per plan terms.',
  NON_PAYABLE_ITEMS: 'Standard consumables and non-payable items are excluded.',
  DUPLICATE_CLAIM: 'A similar request for this patient was recently submitted.',
  UNUSUAL_PATTERN: 'Request flagged for anomaly review by insurer risk checks.',
  HOSPITAL_OUTLIER: 'Estimate is outside the typical range for this procedure.',
};

export function humanizeReasonCode(code: string): string {
  const key = code.trim().toUpperCase();
  return REASON_LABELS[key] || code.replace(/_/g, ' ').toLowerCase().replace(/^\w/, (c) => c.toUpperCase());
}

export const ERROR_CODE_MESSAGES: Record<BackendErrorCode, string> = {
  AUTH_INVALID_SIGNATURE: 'Request signature could not be verified by the service.',
  AUTH_UNKNOWN_SENDER: 'This organization agent is not registered with the counterparty.',
  AUTH_HOSPITAL_SUSPENDED: 'This hospital is currently suspended from the insurer network.',
  CONSENT_MISSING: 'Valid patient consent is needed before proceeding.',
  MSG_EXPIRED: 'The verification request timed out before completion. Please retry.',
  MSG_REPLAY: 'This request was already processed.',
  SCHEMA_INVALID: 'Some submitted fields did not match the expected format. Check the form and retry.',
  POLICY_NOT_FOUND: 'No matching policy was found for these details.',
  IDENTITY_MISMATCH: 'Patient details did not match the policy record.',
  UPSTREAM_UNAVAILABLE: 'The insurer core system is temporarily unavailable. Please retry shortly.',
  RATE_LIMITED: 'Too many requests right now. Wait a moment and try again.',
  INTERNAL: 'An unexpected service error occurred. Share the reference ID with support.',
  ENDPOINT_NOT_CONFIGURED: 'The backend endpoint is not connected yet. Check your API base URL configuration and retry once the service is running.',
  NETWORK_ERROR: 'Unable to reach the backend service. Check your connection or verify the service is running.',
  UNAUTHORIZED: 'Your session is missing or expired. Sign in again with SSO to continue.',
  FORBIDDEN: 'Your current role does not have permission for this action.',
  UNKNOWN: 'The request could not be completed. Please try again.',
};
