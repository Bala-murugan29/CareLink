import type { SemanticTone } from '../ui/Primitives';
import type {
  CaseState,
  EligibilityStatus,
  HospitalNetworkStatus,
  PartnerHealthStatus,
  PreAuthDecisionType,
  ReviewTaskStatus,
  Severity,
  Urgency,
} from '../../types/domain';

export function urgencyMeta(u: Urgency): { tone: SemanticTone; label: string } {
  if (u === 'EMERGENCY') return { tone: 'danger', label: 'Emergency' };
  if (u === 'URGENT') return { tone: 'warning', label: 'Urgent' };
  return { tone: 'neutral', label: 'Planned' };
}

export function severityMeta(s: Severity): { tone: SemanticTone; label: string } {
  if (s === 'CRITICAL') return { tone: 'danger', label: 'Critical' };
  if (s === 'HIGH') return { tone: 'danger', label: 'High' };
  if (s === 'MEDIUM') return { tone: 'warning', label: 'Medium' };
  return { tone: 'neutral', label: 'Low' };
}

export function eligibilityMeta(status?: EligibilityStatus | null): { tone: SemanticTone; label: string } {
  switch (status) {
    case 'ACTIVE':
      return { tone: 'success', label: 'Eligible' };
    case 'GRACE_PERIOD':
      return { tone: 'warning', label: 'Grace period' };
    case 'LAPSED':
    case 'INACTIVE':
      return { tone: 'danger', label: 'Policy not active' };
    case 'NOT_FOUND':
      return { tone: 'danger', label: 'Not found' };
    case 'IDENTITY_MISMATCH':
      return { tone: 'warning', label: 'Identity mismatch' };
    case 'NEEDS_REVIEW':
    case 'PENDING_APPROVAL':
      return { tone: 'warning', label: 'Needs a reviewer' };
    default:
      return { tone: 'info', label: 'Verifying' };
  }
}

export function caseStateMeta(state: CaseState): { tone: SemanticTone; label: string } {
  switch (state) {
    case 'CREATED':
    case 'CONSENT_PENDING':
      return { tone: 'neutral', label: 'Consent pending' };
    case 'CONSENT_OK':
    case 'ELIGIBILITY_SENT':
      return { tone: 'info', label: 'Verifying' };
    case 'ELIGIBILITY_RECEIVED':
      return { tone: 'info', label: 'Eligibility received' };
    case 'PREAUTH_SENT':
      return { tone: 'info', label: 'Pre-auth sent' };
    case 'PREAUTH_DECIDED':
      return { tone: 'success', label: 'Pre-auth decided' };
    case 'ESCALATED':
      return { tone: 'warning', label: 'Needs attention' };
    case 'RESOLVED':
      return { tone: 'success', label: 'Resolved' };
    case 'CLOSED':
      return { tone: 'neutral', label: 'Closed' };
    case 'EXPIRED':
    case 'FAILED':
      return { tone: 'danger', label: state === 'EXPIRED' ? 'Expired' : 'Failed' };
  }
}

export function partnerHealthMeta(status: PartnerHealthStatus): { tone: SemanticTone; label: string } {
  if (status === 'UP') return { tone: 'success', label: 'Online' };
  if (status === 'DEGRADED') return { tone: 'warning', label: 'Degraded' };
  return { tone: 'danger', label: 'Offline' };
}

export function networkStatusMeta(status: HospitalNetworkStatus): { tone: SemanticTone; label: string } {
  if (status === 'IN_NETWORK') return { tone: 'success', label: 'In network' };
  if (status === 'OUT_OF_NETWORK') return { tone: 'warning', label: 'Out of network' };
  return { tone: 'danger', label: 'Suspended' };
}

export function preauthDecisionMeta(d: PreAuthDecisionType): { tone: SemanticTone; label: string } {
  if (d === 'APPROVED') return { tone: 'success', label: 'Approved' };
  if (d === 'PARTIALLY_APPROVED') return { tone: 'warning', label: 'Approved with conditions' };
  if (d === 'NEEDS_REVIEW') return { tone: 'warning', label: 'Needs a reviewer' };
  return { tone: 'danger', label: 'Not approved' };
}

export function reviewStatusMeta(s: ReviewTaskStatus): { tone: SemanticTone; label: string } {
  if (s === 'OPEN') return { tone: 'warning', label: 'Open' };
  if (s === 'IN_PROGRESS') return { tone: 'info', label: 'In review' };
  if (s === 'DONE') return { tone: 'success', label: 'Decided' };
  return { tone: 'danger', label: 'Timed out' };
}
