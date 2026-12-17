import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Clock,
  PlugZap,
  Printer,
  RefreshCw,
  SearchX,
  ShieldAlert,
  UserCheck,
  XCircle,
} from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { usePreferences } from '../../context/PreferencesContext';
import type { BannerState, EligibilityResult, VerificationCase } from '../../types/domain';
import { formatDateIst, formatInrMinor, formatTimeIst, humanizeReasonCode } from '../../utils/format';
import { Button } from '../ui/Primitives';

export function deriveBannerState(vCase: VerificationCase): BannerState {
  if (vCase.insurer_unreachable) return 'UNREACHABLE';
  if (vCase.eligibility?.status) return vCase.eligibility.status;
  if (vCase.state === 'FAILED') return 'UNREACHABLE';
  return 'VERIFYING';
}

interface BannerVisual {
  surface: string;
  headingColor: string;
  icon: ReactNode;
  titleKey: string;
  fallbackTitle: string;
  subtitle: string;
}

function getBannerVisual(state: BannerState, eligibility?: EligibilityResult | null, elapsedSec?: number): BannerVisual {
  switch (state) {
    case 'VERIFYING':
      return {
        surface: 'border-info-line bg-info-soft',
        headingColor: 'text-info',
        icon: <RefreshCw className="animate-verify-pulse h-7 w-7 shrink-0 text-info" aria-hidden="true" />,
        titleKey: 'banner.verifying',
        fallbackTitle: 'Checking with insurer agent…',
        subtitle:
          elapsedSec !== undefined
            ? elapsedSec >= 60
              ? `Elapsed ${elapsedSec}s. You can proceed under the emergency protocol while verification continues.`
              : elapsedSec >= 10
                ? `Still waiting for the insurer response (${elapsedSec}s elapsed).`
                : `Elapsed ${elapsedSec}s.`
            : 'Waiting for signed response from the insurer agent.',
      };
    case 'ACTIVE':
      return {
        surface: 'border-success-line bg-success-soft',
        headingColor: 'text-success',
        icon: <CheckCircle2 className="h-7 w-7 shrink-0 text-success" aria-hidden="true" />,
        titleKey: 'banner.eligible',
        fallbackTitle: 'Eligible — policy active, premium paid',
        subtitle: eligibility?.received_at
          ? `Verified by insurer agent at ${formatTimeIst(eligibility.received_at)}${eligibility.latency_ms ? ` (${Math.max(1, Math.round(eligibility.latency_ms / 1000))}s)` : ''} · valid until ${formatTimeIst(eligibility.valid_until)}`
          : 'Verified active coverage. Proceed with pre-authorization if needed.',
      };
    case 'GRACE_PERIOD':
      return {
        surface: 'border-warning-line bg-warning-soft',
        headingColor: 'text-warning',
        icon: <Clock className="h-7 w-7 shrink-0 text-warning-icon" aria-hidden="true" />,
        titleKey: 'banner.grace',
        fallbackTitle: 'Policy in grace period — coverage confirmed with conditions',
        subtitle: 'Billing has been notified. Confirm renewal terms before final settlement.',
      };
    case 'LAPSED':
    case 'INACTIVE':
      return {
        surface: 'border-danger-line bg-danger-soft',
        headingColor: 'text-danger',
        icon: <XCircle className="h-7 w-7 shrink-0 text-danger" aria-hidden="true" />,
        titleKey: 'banner.lapsed',
        fallbackTitle: 'Policy not active — premium unpaid',
        subtitle: eligibility?.premium_paid_until
          ? `Premium unpaid since ${formatDateIst(eligibility.premium_paid_until)}. Discuss payment options with the family or use emergency protocol if urgent.`
          : 'Discuss payment options with the family or use emergency protocol if urgent.',
      };
    case 'NOT_FOUND':
      return {
        surface: 'border-danger-line bg-danger-soft',
        headingColor: 'text-danger',
        icon: <SearchX className="h-7 w-7 shrink-0 text-danger" aria-hidden="true" />,
        titleKey: 'banner.notFound',
        fallbackTitle: 'No matching policy found',
        subtitle: 'Re-scan the policy card or check the policy number, member ID, and selected insurer.',
      };
    case 'IDENTITY_MISMATCH':
      return {
        surface: 'border-warning-line bg-warning-soft',
        headingColor: 'text-warning',
        icon: <AlertTriangle className="h-7 w-7 shrink-0 text-warning-icon" aria-hidden="true" />,
        titleKey: 'banner.mismatch',
        fallbackTitle: 'Details did not match. A reviewer has been alerted.',
        subtitle: 'Verify the patient name and date of birth against the policy card, or wait for reviewer resolution.',
      };
    case 'NEEDS_REVIEW':
    case 'PENDING_APPROVAL':
      return {
        surface: 'border-warning-line bg-warning-soft',
        headingColor: 'text-warning',
        icon: <UserCheck className="h-7 w-7 shrink-0 text-warning-icon" aria-hidden="true" />,
        titleKey: 'banner.needsReview',
        fallbackTitle: 'Needs a reviewer — assigned for manual check',
        subtitle: eligibility?.escalation?.estimated_minutes
          ? `Reviewer assigned. Estimated response: ${eligibility.escalation.estimated_minutes} min.`
          : 'A human reviewer has been notified. You may proceed under emergency protocol if care cannot wait.',
      };
    case 'UNREACHABLE':
    default:
      return {
        surface: 'border-line-strong bg-subtle',
        headingColor: 'text-ink',
        icon: <PlugZap className="h-7 w-7 shrink-0 text-muted" aria-hidden="true" />,
        titleKey: 'banner.unreachable',
        fallbackTitle: 'Insurer agent offline. Retrying automatically.',
        subtitle: 'Use the emergency protocol if care cannot wait. Auto-retry continues and will reconcile when the insurer responds.',
      };
  }
}

export function VerificationResultBanner({
  vCase,
  nowMs,
  onRequestPreauth,
  onReverify,
  onEmergencyOverride,
  onPrint,
  reverifyLoading,
  canPreauth = true,
  canOverride = true,
}: {
  vCase: VerificationCase;
  nowMs: number;
  onRequestPreauth?: () => void;
  onReverify?: () => void;
  onEmergencyOverride?: () => void;
  onPrint?: () => void;
  reverifyLoading?: boolean;
  canPreauth?: boolean;
  canOverride?: boolean;
}) {
  const { t } = usePreferences();
  const [whyOpen, setWhyOpen] = useState(false);

  const state = deriveBannerState(vCase);
  const elapsedSec = Math.max(0, Math.floor((nowMs - new Date(vCase.created_at).getTime()) / 1000));
  const visual = getBannerVisual(state, vCase.eligibility, Number.isNaN(elapsedSec) ? undefined : elapsedSec);
  const elig = vCase.eligibility;
  const reasons = elig?.reason_codes ?? [];
  const waitingFlags = elig?.waiting_period_flags ?? [];
  const showEmergencyInVerifying = state === 'VERIFYING' && elapsedSec >= 60;

  return (
    <section
      aria-live="polite"
      aria-atomic="true"
      className={`rounded-lg border ${visual.surface} p-5 sm:p-6`}
    >
      <div className="flex flex-col gap-4">
        <div className="flex items-start gap-3.5">
          <div className="mt-0.5">{visual.icon}</div>
          <div className="min-w-0 flex-1">
            <h2 className={`text-balance text-2xl font-semibold leading-tight tracking-tight sm:text-[28px] ${visual.headingColor}`}>
              {t(visual.titleKey) || visual.fallbackTitle}
            </h2>
            <p className="mt-1.5 text-sm text-ink/85">{visual.subtitle}</p>
          </div>
          {onPrint && (
            <Button
              variant="secondary"
              size="sm"
              onClick={onPrint}
              className="no-print hidden sm:inline-flex"
              icon={<Printer className="h-3.5 w-3.5" aria-hidden="true" />}
            >
              {t('common.print')}
            </Button>
          )}
        </div>

        {elig && (
          <dl className="grid grid-cols-2 gap-x-6 gap-y-3 border-t border-line pt-4 sm:grid-cols-3 lg:grid-cols-6">
            <div>
              <dt className="text-xs text-muted">Policy valid</dt>
              <dd className="mt-0.5 font-mono text-sm font-medium tabular-nums text-ink">
                {elig.policy_valid_from && elig.policy_valid_to
                  ? `${formatDateIst(elig.policy_valid_from)} – ${formatDateIst(elig.policy_valid_to)}`
                  : '—'}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Premium</dt>
              <dd className="mt-0.5 text-sm font-medium text-ink">
                {elig.premium_status.replace(/_/g, ' ')}
                {elig.premium_paid_until ? ` · until ${formatDateIst(elig.premium_paid_until)}` : ''}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Balance cover</dt>
              <dd className="mt-0.5 font-mono text-sm font-semibold tabular-nums text-ink">
                {formatInrMinor(elig.balance_sum_insured_minor)}
                {elig.sum_insured_minor ? ` of ${formatInrMinor(elig.sum_insured_minor)}` : ''}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Network hospital</dt>
              <dd className="mt-0.5 text-sm font-medium text-ink">
                {elig.network_hospital ? (elig.cashless_allowed ? 'Yes — cashless allowed' : 'Yes — non-cashless') : 'Out of network'}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Co-pay</dt>
              <dd className="mt-0.5 font-mono text-sm font-medium tabular-nums text-ink">
                {elig.copay_percent !== undefined ? `${elig.copay_percent}%` : '—'}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Plan</dt>
              <dd className="mt-0.5 text-sm font-medium text-ink">{elig.plan_name || '—'}</dd>
            </div>
          </dl>
        )}

        {state === 'UNREACHABLE' && vCase.last_known_snapshot && (
          <div className="border-t border-line pt-3 text-xs text-muted">
            <span className="font-semibold text-ink">Last known snapshot:</span>{' '}
            {vCase.last_known_snapshot.status} · Balance {formatInrMinor(vCase.last_known_snapshot.balance_sum_insured_minor)} · valid until{' '}
            {formatTimeIst(vCase.last_known_snapshot.valid_until)}
          </div>
        )}

        <div className="no-print flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4">
          <div className="flex flex-wrap items-center gap-2.5">
            {(state === 'ACTIVE' || state === 'GRACE_PERIOD') && canPreauth && onRequestPreauth && (
              <Button variant="primary" onClick={onRequestPreauth}>
                {t('banner.requestPreauth')}
              </Button>
            )}
            {(state === 'NOT_FOUND' || state === 'IDENTITY_MISMATCH' || state === 'UNREACHABLE') && onReverify && (
              <Button variant={state === 'NOT_FOUND' ? 'primary' : 'secondary'} onClick={onReverify} loading={reverifyLoading}>
                {t('banner.reverify')}
              </Button>
            )}
            {canOverride &&
              onEmergencyOverride &&
              (state !== 'VERIFYING' || showEmergencyInVerifying) &&
              vCase.outcome !== 'EMERGENCY_OVERRIDE' && (
                <Button
                  variant={state === 'NEEDS_REVIEW' || state === 'UNREACHABLE' ? 'primary' : 'secondary'}
                  onClick={onEmergencyOverride}
                  icon={<ShieldAlert className="h-4 w-4" aria-hidden="true" />}
                >
                  {t('common.emergencyOverride')}
                </Button>
              )}
          </div>

          <button
            type="button"
            onClick={() => setWhyOpen((o) => !o)}
            aria-expanded={whyOpen}
            className="inline-flex min-h-[36px] items-center gap-1.5 text-sm font-medium text-ink underline-offset-4 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            <span>{t('banner.why')}</span>
            {whyOpen ? <ChevronUp className="h-4 w-4" aria-hidden="true" /> : <ChevronDown className="h-4 w-4" aria-hidden="true" />}
          </button>
        </div>

        {whyOpen && (
          <div className="space-y-2 border-t border-line pt-3 text-sm text-ink">
            {reasons.length === 0 && waitingFlags.length === 0 ? (
              <p className="text-muted">No additional reason codes were returned for this state.</p>
            ) : (
              <ul className="list-disc space-y-1 pl-5 text-sm">
                {reasons.map((code) => (
                  <li key={code}>
                    <span>{humanizeReasonCode(code)}</span>{' '}
                    <span className="font-mono text-xs text-muted">({code})</span>
                  </li>
                ))}
                {waitingFlags.map((flag) => (
                  <li key={flag}>
                    <span>{humanizeReasonCode(flag)}</span>{' '}
                    <span className="font-mono text-xs text-muted">({flag})</span>
                  </li>
                ))}
              </ul>
            )}
            {elig?.identity_match_score !== undefined && (
              <p className="font-mono text-xs tabular-nums text-muted">
                Identity match score: {(elig.identity_match_score * 100).toFixed(0)}%
              </p>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
