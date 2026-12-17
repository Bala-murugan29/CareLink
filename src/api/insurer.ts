import { ENV } from '../config/env';
import type {
  AuditEntry,
  HospitalKey,
  HospitalNetworkStatus,
  HospitalRegistryEntry,
  InsurerMetricsSummary,
  ReviewDecisionRequest,
  ReviewDetail,
  ReviewTask,
  RiskFlag,
  RuleSet,
  RuleSimulationRequest,
  RuleSimulationResponse,
  RuleVersion,
  Threshold,
} from '../types/domain';
import { apiRequest } from './client';

const BASE = () => ENV.insurerApiBaseUrl;

export const insurerApi = {
  listReviews: async (
    params: { status?: string; priority?: string; hospital_id?: string; q?: string } = {},
    signal?: AbortSignal,
  ): Promise<ReviewTask[]> => {
    const res = await apiRequest<ReviewTask[] | { items: ReviewTask[] }>(BASE(), '/reviews', {
      query: params,
      signal,
    });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  getReview: (reviewId: string, signal?: AbortSignal) =>
    apiRequest<ReviewDetail>(BASE(), `/reviews/${encodeURIComponent(reviewId)}`, { signal }),

  submitDecision: (reviewId: string, payload: ReviewDecisionRequest) =>
    apiRequest<{ review_id: string; status: string; decided_at: string }>(
      BASE(),
      `/reviews/${encodeURIComponent(reviewId)}/decision`,
      { method: 'POST', body: payload },
    ),

  listHospitals: async (signal?: AbortSignal): Promise<HospitalRegistryEntry[]> => {
    const res = await apiRequest<HospitalRegistryEntry[] | { items: HospitalRegistryEntry[] }>(BASE(), '/hospitals', {
      signal,
    });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  registerHospital: (payload: {
    name: string;
    hospital_code: string;
    registration_no: string;
    agent_id: string;
    cashless_enabled: boolean;
  }) =>
    apiRequest<HospitalRegistryEntry>(BASE(), '/hospitals', {
      method: 'POST',
      body: payload,
    }),

  updateHospitalStatus: (
    hospitalId: string,
    payload: { network_status?: HospitalNetworkStatus; cashless_enabled?: boolean; reason: string },
  ) =>
    apiRequest<HospitalRegistryEntry>(BASE(), `/hospitals/${encodeURIComponent(hospitalId)}/status`, {
      method: 'PUT',
      body: payload,
    }),

  registerHospitalKey: (
    hospitalId: string,
    payload: { key_id: string; public_key_pem: string; algorithm: 'ED25519'; valid_to?: string; reason?: string },
  ) =>
    apiRequest<HospitalKey>(BASE(), `/hospitals/${encodeURIComponent(hospitalId)}/keys`, {
      method: 'POST',
      body: payload,
    }),

  listRules: async (signal?: AbortSignal): Promise<RuleSet[]> => {
    const res = await apiRequest<RuleSet[] | { items: RuleSet[] }>(BASE(), '/rules', { signal });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  createRule: (payload: Omit<RuleSet, 'created_at' | 'versions'>) =>
    apiRequest<RuleSet>(BASE(), '/rules', {
      method: 'POST',
      body: payload,
    }),

  publishRuleVersion: (
    ruleId: string,
    payload: { definition: Record<string, unknown>; status?: 'DRAFT' | 'PENDING_APPROVAL' | 'ACTIVE'; approval_note?: string },
  ) =>
    apiRequest<RuleVersion>(BASE(), `/rules/${encodeURIComponent(ruleId)}/versions`, {
      method: 'POST',
      body: payload,
    }),

  simulateRules: (payload: RuleSimulationRequest) =>
    apiRequest<RuleSimulationResponse>(BASE(), '/rules/simulate', {
      method: 'POST',
      body: payload,
    }),

  listThresholds: async (signal?: AbortSignal): Promise<Threshold[]> => {
    const res = await apiRequest<Threshold[] | { items: Threshold[] }>(BASE(), '/thresholds', { signal });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  updateThresholds: (thresholds: Threshold[]) =>
    apiRequest<{ items: Threshold[] }>(BASE(), '/thresholds', {
      method: 'PUT',
      body: { items: thresholds },
    }),

  listFlags: async (params: { flag_type?: string; reviewed?: string } = {}, signal?: AbortSignal): Promise<RiskFlag[]> => {
    const res = await apiRequest<RiskFlag[] | { items: RiskFlag[] }>(BASE(), '/flags', {
      query: params,
      signal,
    });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  searchAuditMessages: async (
    params: {
      hospital_id?: string;
      patient_ref?: string;
      from?: string;
      to?: string;
      action?: string;
      officer?: string;
      kind?: string;
    } = {},
    signal?: AbortSignal,
  ): Promise<AuditEntry[]> => {
    const res = await apiRequest<AuditEntry[] | { items: AuditEntry[] }>(BASE(), '/audit/messages', {
      query: params,
      signal,
    });
    return Array.isArray(res) ? res : res?.items ?? [];
  },

  getMetricsSummary: (params: { from?: string; to?: string } = {}, signal?: AbortSignal) =>
    apiRequest<InsurerMetricsSummary>(BASE(), '/metrics/summary', {
      query: params,
      signal,
    }),

  pingPath: (path: string) => apiRequest<unknown>(BASE(), path, { method: 'GET' }),
};
