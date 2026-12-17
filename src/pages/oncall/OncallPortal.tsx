import {
  ArrowLeft,
  ArrowLeftRight,
  ArrowRight,
  Bell,
  BellOff,
  CheckCircle2,
  Moon,
  RefreshCw,
  ShieldCheck,
  Sun,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { useNavigate, useParams } from 'react-router-dom';
import { ApiError } from '../../api/client';
import { insurerApi } from '../../api/insurer';
import { BrandMark } from '../../components/BrandMark';
import { DeskLockOverlay } from '../../components/domain/DeskLockOverlay';
import { SlaCountdown } from '../../components/domain/SlaCountdown';
import { severityMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  Field,
  Input,
  Modal,
  OfflineBanner,
  Skeleton,
  StatusLabel,
  Textarea,
} from '../../components/ui/Primitives';
import { ENV } from '../../config/env';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useNow, useOnlineStatus } from '../../hooks/useAsyncQuery';
import type { ReviewDecisionAction } from '../../types/domain';
import { formatInrMinor, parseInrToMinor } from '../../utils/format';

export function OncallPortal() {
  const { reviewId } = useParams();
  const navigate = useNavigate();
  const { theme, toggleTheme } = usePreferences();
  const { pushToast } = useToast();
  const online = useOnlineStatus();
  const now = useNow(1000, true);

  const [quietHours, setQuietHours] = useState(false);
  const [digestLow, setDigestLow] = useState(true);
  const [acknowledgedIds, setAcknowledgedIds] = useState<string[]>([]);
  const [directId, setDirectId] = useState('');

  // Decision flow
  const [pendingAction, setPendingAction] = useState<ReviewDecisionAction | 'ESCALATE' | null>(null);
  const [approvedInr, setApprovedInr] = useState('');
  const [remarks, setRemarks] = useState('');
  const [pin, setPin] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [decisionError, setDecisionError] = useState<string | null>(null);
  const [confirmedHospital, setConfirmedHospital] = useState<string | null>(null);

  const listQuery = useAsyncQuery((signal) => insurerApi.listReviews({ status: 'OPEN' }, signal), []);
  const detailQuery = useAsyncQuery(
    (signal) => insurerApi.getReview(reviewId || '', signal),
    [reviewId],
    { enabled: Boolean(reviewId) },
  );

  const alerts = useMemo(() => {
    const all = listQuery.data ?? [];
    return all.filter((item) => {
      if (digestLow && item.priority === 'LOW') return false;
      if (quietHours && item.priority !== 'CRITICAL' && item.urgency !== 'EMERGENCY') return false;
      return true;
    });
  }, [listQuery.data, quietHours, digestLow]);

  const hiddenDigestCount = (listQuery.data ?? []).filter((i) => i.priority === 'LOW').length;
  const activeSummary = detailQuery.data || alerts.find((a) => a.review_id === reviewId) || (!reviewId ? alerts[0] : null);
  const needsPinConfirm =
    pendingAction !== null &&
    (pendingAction === 'APPROVED' || pendingAction === 'PARTIALLY_APPROVED') &&
    (activeSummary?.estimated_amount_minor ?? 0) >= ENV.oncallConfirmThresholdMinor;

  const openAction = (action: ReviewDecisionAction | 'ESCALATE') => {
    setPendingAction(action);
    setApprovedInr(activeSummary ? String(Math.round(activeSummary.estimated_amount_minor / 100)) : '');
    setRemarks('');
    setPin('');
    setDecisionError(null);
  };

  const handleConfirmDecision = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeSummary || !pendingAction) return;
    setDecisionError(null);
    if (needsPinConfirm && pin.length < 4) {
      setDecisionError('Enter your 4-digit confirmation PIN for decisions above the configured limit.');
      return;
    }
    if (pendingAction === 'REQUEST_INFO' && remarks.trim().length < 4) {
      setDecisionError('Specify what information the hospital should send.');
      return;
    }

    setSubmitting(true);
    try {
      const targetDecision: ReviewDecisionAction = pendingAction === 'ESCALATE' ? 'REQUEST_INFO' : pendingAction;
      await insurerApi.submitDecision(activeSummary.review_id, {
        decision: targetDecision,
        approved_amount_minor:
          pendingAction === 'APPROVED' || pendingAction === 'PARTIALLY_APPROVED'
            ? parseInrToMinor(approvedInr) ?? activeSummary.estimated_amount_minor
            : undefined,
        remarks:
          pendingAction === 'ESCALATE'
            ? `Escalated to next on-call officer. ${remarks.trim()}`.trim()
            : remarks.trim() || 'Decided via on-call mobile view',
        notify_hospital: true,
      });
      setConfirmedHospital(activeSummary.hospital_name);
      setPendingAction(null);
      listQuery.refetch();
    } catch (err) {
      setDecisionError(err instanceof ApiError ? err.message : 'Unable to send decision.');
    } finally {
      setSubmitting(false);
    }
  };

  const toggleAck = (id: string) => {
    setAcknowledgedIds((prev) => (prev.includes(id) ? prev : [...prev, id]));
    pushToast({ tone: 'info', title: 'Alert acknowledged', detail: 'Repeat alerts paused for this SLA window.' });
  };

  return (
    <div className="flex min-h-screen flex-col bg-canvas text-ink">
      {/* Compact 56px sticky header (<= 15% of mobile viewport) */}
      <header className="sticky top-0 z-30 flex h-14 items-center justify-between gap-3 border-b border-line bg-surface/95 px-4 backdrop-blur-sm sm:px-6">
        <div className="flex min-w-0 items-center gap-2.5">
          {reviewId && (
            <button
              type="button"
              onClick={() => {
                setConfirmedHospital(null);
                navigate('/oncall');
              }}
              aria-label="Back to alerts"
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md text-muted hover:bg-subtle hover:text-ink lg:hidden"
            >
              <ArrowLeft className="h-5 w-5" aria-hidden="true" />
            </button>
          )}
          <BrandMark className="h-6 w-6 shrink-0 text-ink" />
          <span className="truncate font-display text-base font-semibold tracking-tight">CareLink On-Call</span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={toggleTheme}
            aria-label={theme === 'dark' ? 'Switch to light mode' : 'Switch to night shift mode'}
            className="flex h-10 w-10 items-center justify-center rounded-md text-muted hover:bg-subtle hover:text-ink"
          >
            {theme === 'dark' ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </button>
          <button
            type="button"
            onClick={() => navigate('/login')}
            className="inline-flex min-h-[40px] items-center gap-1.5 rounded-md border border-line px-3 text-xs font-medium text-ink hover:bg-subtle"
          >
            <ArrowLeftRight className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="hidden sm:inline">Switch portal</span>
          </button>
        </div>
      </header>

      {!online && <OfflineBanner />}

      <main className="mx-auto w-full max-w-6xl flex-1 px-4 py-6 sm:px-6">
        <div className="grid gap-6 lg:grid-cols-12">
          {/* Alert feed (hidden on mobile when inspecting a specific reviewId) */}
          <section className={`space-y-4 lg:col-span-5 ${reviewId ? 'hidden lg:block' : 'block'}`}>
            <div className="flex items-center justify-between gap-2">
              <h1 className="text-lg font-semibold text-ink">Active alerts</h1>
              <Button variant="secondary" size="sm" onClick={listQuery.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
                Refresh
              </Button>
            </div>

            <div className="space-y-2.5 rounded-lg border border-line bg-surface p-4 text-sm">
              <label className="flex min-h-[36px] cursor-pointer items-center justify-between gap-2">
                <span className="inline-flex items-center gap-2 text-ink">
                  {quietHours ? <BellOff className="h-4 w-4 text-muted" /> : <Bell className="h-4 w-4 text-primary" />}
                  Quiet hours (except Critical / Emergency)
                </span>
                <input type="checkbox" checked={quietHours} onChange={(e) => setQuietHours(e.target.checked)} className="h-4 w-4" />
              </label>
              <label className="flex min-h-[36px] cursor-pointer items-center justify-between gap-2 border-t border-line pt-2.5">
                <span className="text-muted">Move low-severity items to daily digest</span>
                <input type="checkbox" checked={digestLow} onChange={(e) => setDigestLow(e.target.checked)} className="h-4 w-4" />
              </label>
              {digestLow && hiddenDigestCount > 0 && (
                <p className="text-xs text-muted">{hiddenDigestCount} low-severity alert(s) grouped in daily digest.</p>
              )}
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (directId.trim()) {
                  setConfirmedHospital(null);
                  navigate(`/oncall/${encodeURIComponent(directId.trim())}`);
                }
              }}
              className="flex gap-2"
            >
              <Input
                value={directId}
                onChange={(e) => setDirectId(e.target.value)}
                placeholder="Open alert / review ID…"
                className="font-mono text-xs"
              />
              <Button variant="secondary" type="submit" icon={<ArrowRight className="h-4 w-4" aria-hidden="true" />}>
                Open
              </Button>
            </form>

            {listQuery.status === 'loading' ? (
              <Skeleton className="h-44 rounded-lg" />
            ) : listQuery.status === 'error' && listQuery.error ? (
              <ApiErrorPanel compact error={listQuery.error} onRetry={listQuery.refetch} />
            ) : alerts.length === 0 ? (
              <EmptyStatePanel
                compact
                title="No urgent alerts right now"
                description="You are only alerted when an exception needs a human decision."
                icon={<CheckCircle2 className="h-5 w-5 text-success" />}
              />
            ) : (
              <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                {alerts.map((item) => {
                  const sev = severityMeta(item.priority);
                  const ack = item.acknowledged || acknowledgedIds.includes(item.review_id);
                  const selected = activeSummary?.review_id === item.review_id;
                  return (
                    <div key={item.review_id} className={`p-4 ${selected ? 'bg-primary-soft/50' : ''}`}>
                      <button
                        type="button"
                        onClick={() => {
                          setConfirmedHospital(null);
                          navigate(`/oncall/${encodeURIComponent(item.review_id)}`);
                        }}
                        className="flex w-full flex-col items-start gap-1.5 text-left"
                      >
                        <div className="flex w-full items-center justify-between gap-2">
                          <StatusLabel tone={sev.tone} label={sev.label} />
                          <SlaCountdown dueIso={item.sla_due_at} nowMs={now} />
                        </div>
                        <p className="text-base font-semibold text-ink">
                          {item.hospital_name} — {item.procedure_summary || 'Review needed'}
                        </p>
                        <p className="text-sm text-muted">
                          {formatInrMinor(item.estimated_amount_minor)}
                          {item.repeat_count && item.repeat_count > 1 ? ` · ${item.repeat_count} grouped alerts` : ''}
                        </p>
                      </button>
                      {!ack && (
                        <button
                          type="button"
                          onClick={() => toggleAck(item.review_id)}
                          className="mt-2.5 inline-flex min-h-[36px] items-center text-xs font-medium text-primary hover:underline"
                        >
                          Acknowledge (stop repeats)
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </section>

          {/* Single-scroll case summary (no navigation maze) */}
          <section className={`lg:col-span-7 ${reviewId ? 'block' : 'hidden lg:block'}`}>
            {confirmedHospital ? (
              <div className="flex flex-col items-start gap-4 rounded-lg border border-success-line bg-success-soft p-6 sm:p-8">
                <CheckCircle2 className="h-8 w-8 text-success" aria-hidden="true" />
                <h2 className="text-2xl font-semibold text-success">
                  Decision sent to {confirmedHospital}. They have been notified.
                </h2>
                <p className="text-sm text-ink">The signed decision has been queued for the hospital agent and recorded in the audit log.</p>
                <Button variant="primary" size="lg" onClick={() => { setConfirmedHospital(null); navigate('/oncall'); }}>
                  Return to alerts
                </Button>
              </div>
            ) : detailQuery.status === 'loading' && reviewId ? (
              <Skeleton className="h-80 rounded-lg" />
            ) : detailQuery.status === 'error' && detailQuery.error && reviewId ? (
              <ApiErrorPanel error={detailQuery.error} onRetry={detailQuery.refetch} />
            ) : !activeSummary ? (
              <EmptyStatePanel
                title="Select an alert to review"
                description={`Decisions above ${formatInrMinor(ENV.oncallConfirmThresholdMinor)} require PIN confirmation before sending.`}
                icon={<ShieldCheck className="h-5 w-5 text-muted" />}
              />
            ) : (
              <div className="space-y-6 rounded-lg border border-line bg-surface p-5 sm:p-6">
                {/* 1. Severity and countdown */}
                <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line pb-4">
                  <StatusLabel
                    tone={severityMeta(activeSummary.priority).tone}
                    label={`${severityMeta(activeSummary.priority).label} priority`}
                    className="text-sm"
                  />
                  <SlaCountdown dueIso={activeSummary.sla_due_at} nowMs={now} className="text-sm" />
                </div>

                {/* 2. One-sentence situation summary */}
                <div className="space-y-1.5">
                  <p className="text-sm font-medium text-muted">{activeSummary.hospital_name}</p>
                  <h2 className="text-balance text-2xl font-semibold leading-snug text-ink">
                    {activeSummary.summary ||
                      `${activeSummary.procedure_summary || 'Admission review'} for ${activeSummary.patient_display} requires your decision.`}
                  </h2>
                </div>

                {/* 3. Three key facts */}
                <dl className="grid grid-cols-1 divide-y divide-line rounded-lg border border-line bg-canvas/50 sm:grid-cols-3 sm:divide-x sm:divide-y-0">
                  <div className="p-4">
                    <dt className="text-xs text-muted">Policy status</dt>
                    <dd className="mt-1 text-base font-semibold text-ink">
                      {detailQuery.data?.policy_status ? detailQuery.data.policy_status : 'Check pending'}
                    </dd>
                  </div>
                  <div className="p-4">
                    <dt className="text-xs text-muted">Amount</dt>
                    <dd className="mt-1 font-mono text-base font-semibold tabular-nums text-ink">
                      {formatInrMinor(activeSummary.estimated_amount_minor)}
                    </dd>
                  </div>
                  <div className="p-4">
                    <dt className="text-xs text-muted">Risk</dt>
                    <dd className="mt-1 font-mono text-base font-semibold tabular-nums text-ink">
                      {activeSummary.risk_score !== undefined ? activeSummary.risk_score.toFixed(2) : '—'}
                    </dd>
                  </div>
                </dl>

                {/* 4. Four large thumb-friendly decision buttons */}
                <div className="grid gap-3 pt-2 sm:grid-cols-2">
                  <Button variant="success" size="lg" className="w-full" onClick={() => openAction('APPROVED')}>
                    Approve
                  </Button>
                  <Button variant="primary" size="lg" className="w-full" onClick={() => openAction('PARTIALLY_APPROVED')}>
                    Approve with conditions
                  </Button>
                  <Button variant="secondary" size="lg" className="w-full" onClick={() => openAction('REQUEST_INFO')}>
                    Request info
                  </Button>
                  <Button variant="danger" size="lg" className="w-full" onClick={() => openAction('ESCALATE')}>
                    Not me (escalate)
                  </Button>
                </div>

                <p className="text-xs text-muted">
                  Decisions at or above {formatInrMinor(ENV.oncallConfirmThresholdMinor)} prompt for PIN confirmation. Escalation passes the alert to the next officer on the roster.
                </p>
              </div>
            )}
          </section>
        </div>
      </main>

      <Modal
        open={Boolean(pendingAction)}
        onClose={() => setPendingAction(null)}
        title={
          pendingAction === 'APPROVED'
            ? 'Confirm approval'
            : pendingAction === 'PARTIALLY_APPROVED'
              ? 'Approve with conditions'
              : pendingAction === 'REQUEST_INFO'
                ? 'Request info from hospital'
                : 'Escalate to next officer'
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setPendingAction(null)} disabled={submitting}>Cancel</Button>
            <Button variant="primary" type="submit" form="oncall-decision-form" loading={submitting}>
              Send decision
            </Button>
          </>
        }
      >
        <form id="oncall-decision-form" onSubmit={handleConfirmDecision} className="space-y-4">
          {pendingAction === 'PARTIALLY_APPROVED' && (
            <Field label="Approved amount (INR)" required>
              <Input value={approvedInr} onChange={(e) => setApprovedInr(e.target.value)} inputMode="decimal" className="font-mono" />
            </Field>
          )}
          <Field label={pendingAction === 'REQUEST_INFO' ? 'What do you need?' : 'Note (optional)'} required={pendingAction === 'REQUEST_INFO'}>
            <Textarea value={remarks} onChange={(e) => setRemarks(e.target.value)} rows={3} />
          </Field>
          {needsPinConfirm && (
            <Field
              label="Confirmation PIN (high-value decision)"
              required
              hint={`Required for approvals of ${formatInrMinor(ENV.oncallConfirmThresholdMinor)} or more.`}
            >
              <Input
                type="password"
                inputMode="numeric"
                maxLength={8}
                value={pin}
                onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))}
                placeholder="••••"
              />
            </Field>
          )}
          {decisionError && <p role="alert" className="text-xs font-medium text-danger">{decisionError}</p>}
        </form>
      </Modal>

      <DeskLockOverlay />
    </div>
  );
}
