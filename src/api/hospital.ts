import { ENV } from '../config/env';
import type {
  AuditEntry,
  ConsentMethod,
  ConsentPurpose,
  CreateCaseRequest,
  CreateCaseResponse,
  DocumentKind,
  DocumentRef,
  EscalationPolicyRule,
  HospitalDashboardSummary,
  InsurerPartner,
  OncallRoster,
  PatientAccessEntry,
  PolicyCardScanResponse,
  PreAuthResponse,
  PreAuthSubmitRequest,
  VerificationCase,
} from '../types/domain';
import { apiRequest } from './client';

const BASE = () => ENV.hospitalApiBaseUrl;

export interface ListCasesParams {
  status?: string;
  date?: string;
  urgency?: string;
  assignee?: string;
  q?: string;
  signal?: AbortSignal;
}

export const hospitalApi = {
  createCase: (payload: CreateCaseRequest, idempotencyKey?: string) =>
    apiRequest<CreateCaseResponse>(BASE(), '/cases', {
      method: 'POST',
      body: payload,
      idempotencyKey,
    }),

  listCases: async (params: ListCasesParams = {}): Promise<VerificationCase[]> => {
    const res = await apiRequest<VerificationCase[] | { items: VerificationCase[] }>(BASE(), '/cases', {
      query: {
        status: params.status,
        date: params.date,
        urgency: params.urgency,
        assignee: params.assignee,
        q: params.q,
      },
      signal: params.signal,
    });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  getCase: (caseId: string, signal?: AbortSignal) =>
    apiRequest<VerificationCase>(BASE(), `/cases/${encodeURIComponent(caseId)}`, { signal }),

  recordConsent: (
    caseId: string,
    payload: { purpose: ConsentPurpose; method: ConsentMethod; granted: boolean; otp_code?: string; note?: string },
  ) =>
    apiRequest<{ consent_id: string; status: string }>(BASE(), `/cases/${encodeURIComponent(caseId)}/consent`, {
      method: 'POST',
      body: payload,
    }),

  reverifyEligibility: (caseId: string) =>
    apiRequest<{ case_id: string; status: string; eta_seconds?: number }>(
      BASE(),
      `/cases/${encodeURIComponent(caseId)}/verify`,
      { method: 'POST' },
    ),

  submitPreAuth: (caseId: string, payload: PreAuthSubmitRequest) =>
    apiRequest<PreAuthResponse>(BASE(), `/cases/${encodeURIComponent(caseId)}/preauth`, {
      method: 'POST',
      body: payload,
    }),

  uploadDocument: (caseId: string, file: File, kind: DocumentKind) => {
    const formData = new FormData();
    formData.append('file', file);
    formData.append('kind', kind);
    return apiRequest<DocumentRef>(BASE(), `/cases/${encodeURIComponent(caseId)}/documents`, {
      method: 'POST',
      formData,
    });
  },

  emergencyOverride: (caseId: string, reason: string) =>
    apiRequest<{ case_id: string; outcome: string; logged_at: string }>(
      BASE(),
      `/cases/${encodeURIComponent(caseId)}/override`,
      { method: 'POST', body: { reason } },
    ),

  resolveEscalation: (
    caseId: string,
    escalationId: string,
    payload: { action: 'RESOLVE' | 'REASSIGN' | 'REQUEST_INFO'; resolution: string; assignee_id?: string },
  ) =>
    apiRequest<{ id: string; status: string }>(
      BASE(),
      `/cases/${encodeURIComponent(caseId)}/escalations/${encodeURIComponent(escalationId)}/resolve`,
      { method: 'POST', body: payload },
    ),

  getCaseAudit: async (caseId: string, signal?: AbortSignal): Promise<AuditEntry[]> => {
    const res = await apiRequest<AuditEntry[] | { items: AuditEntry[] }>(
      BASE(),
      `/cases/${encodeURIComponent(caseId)}/audit`,
      { signal },
    );
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  scanPolicyCard: (file: File) => {
    const formData = new FormData();
    formData.append('file', file);
    return apiRequest<PolicyCardScanResponse>(BASE(), '/scan/policy-card', {
      method: 'POST',
      formData,
    });
  },

  listInsurers: async (signal?: AbortSignal): Promise<InsurerPartner[]> => {
    const res = await apiRequest<InsurerPartner[] | { items: InsurerPartner[] }>(BASE(), '/insurers', { signal });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  getDashboardSummary: (
    filters: { from?: string; to?: string; insurer_id?: string; urgency?: string } = {},
    signal?: AbortSignal,
  ) =>
    apiRequest<HospitalDashboardSummary>(BASE(), '/dashboard/summary', {
      query: filters,
      signal,
    }),

  getEscalationPolicy: async (signal?: AbortSignal): Promise<EscalationPolicyRule[]> => {
    const res = await apiRequest<EscalationPolicyRule[] | { rules: EscalationPolicyRule[] }>(
      BASE(),
      '/settings/escalation-policy',
      { signal },
    );
    return Array.isArray(res) ? res : res?.rules ?? [];
  },

  updateEscalationPolicy: (rules: EscalationPolicyRule[]) =>
    apiRequest<{ rules: EscalationPolicyRule[] }>(BASE(), '/settings/escalation-policy', {
      method: 'PUT',
      body: { rules },
    }),

  listOncallRosters: async (signal?: AbortSignal): Promise<OncallRoster[]> => {
    const res = await apiRequest<OncallRoster[] | { items: OncallRoster[] }>(BASE(), '/oncall/rosters', { signal });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  saveOncallRoster: (roster: Omit<OncallRoster, 'id' | 'created_at'> & { id?: string }) =>
    apiRequest<OncallRoster>(BASE(), '/oncall/rosters', {
      method: 'POST',
      body: roster,
    }),

  // Extension hooks flagged for backend alignment
  logRevealField: (caseId: string, field: string, reason: string) =>
    apiRequest<{ logged: boolean }>(BASE(), `/cases/${encodeURIComponent(caseId)}/reveal`, {
      method: 'POST',
      body: { field, reason },
    }),

  revokeConsent: (caseId: string, reason?: string) =>
    apiRequest<{ revoked_at: string }>(BASE(), `/cases/${encodeURIComponent(caseId)}/consent/revoke`, {
      method: 'POST',
      body: { reason: reason || 'Patient revoked consent' },
    }),

  getPatientAccessHistory: async (caseId: string, signal?: AbortSignal): Promise<PatientAccessEntry[]> => {
    const res = await apiRequest<PatientAccessEntry[] | { items: PatientAccessEntry[] }>(
      BASE(),
      `/cases/${encodeURIComponent(caseId)}/access-history`,
      { signal },
    );
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  pingPath: (path: string) => apiRequest<unknown>(BASE(), path, { method: 'GET' }),
};
