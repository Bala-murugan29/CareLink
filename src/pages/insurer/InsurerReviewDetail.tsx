import { ArrowLeft, CheckCircle2, ChevronDown, ChevronUp, XCircle } from 'lucide-react';
import { useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { ApiError } from '../../api/client';
import { insurerApi } from '../../api/insurer';
import { SlaCountdown } from '../../components/domain/SlaCountdown';
import { preauthDecisionMeta, severityMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  Field,
  Input,
  Modal,
  Select,
  Skeleton,
  StatusLabel,
  Textarea,
} from '../../components/ui/Primitives';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useNow } from '../../hooks/useAsyncQuery';
import type { ReviewDecisionAction } from '../../types/domain';
import { formatDateIst, formatInrMinor, humanizeReasonCode, parseInrToMinor } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

const REJECTION_REASONS = [
  { value: 'POLICY_EXCLUSION', label: 'Excluded under policy terms' },
  { value: 'WAITING_PERIOD_ACTIVE', label: 'Waiting period still active' },
  { value: 'INSUFFICIENT_DOCUMENTATION', label: 'Insufficient clinical documentation' },
  { value: 'NOT_MEDICALLY_NECESSARY', label: 'Not medically necessary per guidelines' },
  { value: 'POLICY_INACTIVE', label: 'Policy inactive or lapsed' },
  { value: 'IDENTITY_MISMATCH', label: 'Unresolved identity mismatch' },
];

const CONDITION_OPTIONS = ['room_rent_cap', 'copay_applicable', 'non_payable_items', 'icu_sub_limit', 'final_bill_audit'];

export function InsurerReviewDetail() {
  const { reviewId = '' } = useParams();
  const navigate = useNavigate();
  const { pushToast } = useToast();
  const now = useNow(1000, true);

  const [expanded, setExpanded] = useState<'trace' | 'similar' | 'hospital' | null>('trace');
  const [decisionModal, setDecisionModal] = useState<ReviewDecisionAction | null>(null);
  const [approvedInr, setApprovedInr] = useState('');
  const [conditions, setConditions] = useState<string[]>([]);
  const [reasonCode, setReasonCode] = useState('');
  const [remarks, setRemarks] = useState('');
  const [notifyHospital, setNotifyHospital] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const query = useAsyncQuery((signal) => insurerApi.getReview(reviewId, signal), [reviewId], { enabled: Boolean(reviewId) });
  const rev = query.data;

  const openDecision = (action: ReviewDecisionAction) => {
    setDecisionModal(action);
    setApprovedInr(rev ? String(Math.round(rev.estimated_amount_minor / 100)) : '');
    setConditions([]);
    setReasonCode('');
    setRemarks('');
    setFormError(null);
  };

  const handleSubmitDecision = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!decisionModal) return;
    setFormError(null);

    if (decisionModal === 'REJECTED' && !reasonCode) {
      setFormError('Select a controlled rejection reason.');
      return;
    }
    if ((decisionModal === 'REJECTED' || decisionModal === 'REQUEST_INFO') && remarks.trim().length < 5) {
      setFormError('Enter remarks explaining the decision or requested details.');
      return;
    }

    const approvedMinor =
      decisionModal === 'APPROVED' || decisionModal === 'PARTIALLY_APPROVED'
        ? parseInrToMinor(approvedInr) ?? undefined
        : undefined;

    if (decisionModal === 'PARTIALLY_APPROVED' && !approvedMinor) {
      setFormError('Enter the approved amount in INR.');
      return;
    }

    setSubmitting(true);
    try {
      await insurerApi.submitDecision(reviewId, {
        decision: decisionModal,
        approved_amount_minor: approvedMinor,
        conditions: conditions.length > 0 ? conditions : undefined,
        reason_code: reasonCode || undefined,
        remarks: remarks.trim(),
        notify_hospital: notifyHospital,
      });
      pushToast({
        tone: 'success',
        title: `Decision recorded (${decisionModal.replace(/_/g, ' ').toLowerCase()})`,
        detail: notifyHospital ? 'Hospital agent has been notified.' : undefined,
      });
      setDecisionModal(null);
      navigate('/insurer/reviews');
    } catch (err) {
      setFormError(err instanceof ApiError ? err.message : 'Could not submit decision.');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <InsurerLayout breadcrumbs={[{ label: 'Review queue', to: '/insurer/reviews' }, { label: `#${reviewId.slice(0, 10)}` }]}>
      <div className="space-y-6">
        <Link to="/insurer/reviews" className="inline-flex items-center gap-1.5 text-sm font-medium text-muted hover:text-ink">
          <ArrowLeft className="h-4 w-4" aria-hidden="true" />
          Back to review queue
        </Link>

        {query.status === 'loading' ? (
          <Skeleton className="h-72 rounded-lg" />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : !rev ? (
          <EmptyStatePanel title="Review task not found" />
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-4 rounded-lg border border-line bg-surface px-5 py-4">
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5">
                <h1 className="text-lg font-semibold text-ink">Review #{rev.review_id.slice(0, 10)}</h1>
                <span aria-hidden="true" className="text-muted">·</span>
                <StatusLabel tone={severityMeta(rev.priority).tone} label={`Priority: ${severityMeta(rev.priority).label}`} />
                <span aria-hidden="true" className="text-muted">·</span>
                <span className="text-sm text-ink">{rev.hospital_name}</span>
              </div>
              <SlaCountdown dueIso={rev.sla_due_at} nowMs={now} className="text-sm" />
            </div>

            {/* 3-column independent review workspace */}
            <div className="grid divide-y divide-line rounded-lg border border-line bg-surface lg:grid-cols-3 lg:divide-x lg:divide-y-0">
              <section className="space-y-3 p-5">
                <h2 className="text-xs font-semibold text-muted">Patient / policy</h2>
                <p className="text-base font-semibold text-ink">{rev.patient_display}</p>
                <p className="font-mono text-xs text-muted">{rev.policy_number_masked} · {rev.plan_name || '—'}</p>
                <dl className="space-y-2 border-t border-line pt-3 text-sm">
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Policy status</dt>
                    <dd className="font-medium text-ink">{rev.policy_status}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Premium</dt>
                    <dd className="text-ink">{rev.premium_status}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Balance</dt>
                    <dd className="font-mono font-semibold tabular-nums text-ink">{formatInrMinor(rev.balance_sum_insured_minor)}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Waiting period</dt>
                    <dd className="text-ink">{rev.waiting_period_summary || 'OK'}</dd>
                  </div>
                </dl>
              </section>

              <section className="space-y-3 p-5">
                <h2 className="text-xs font-semibold text-muted">Request</h2>
                <p className="text-base font-semibold text-ink">{rev.procedure_summary || rev.procedure_codes?.join(', ') || 'Pre-authorization'}</p>
                <p className="font-mono text-xs text-muted">{rev.diagnosis_codes?.join(', ') || 'No ICD-10 provided'}</p>
                <dl className="space-y-2 border-t border-line pt-3 text-sm">
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Estimate</dt>
                    <dd className="font-mono font-semibold tabular-nums text-ink">{formatInrMinor(rev.estimated_amount_minor)}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Emergency</dt>
                    <dd className="text-ink">{rev.emergency_flag ? 'Yes' : 'No'}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Expected stay</dt>
                    <dd className="font-mono text-ink">{rev.expected_stay_days ?? '—'} days</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Documents</dt>
                    <dd className="text-ink">{rev.documents_count ?? rev.documents?.length ?? 0} attached</dd>
                  </div>
                </dl>
                {rev.clinical_summary && <p className="border-t border-line pt-3 text-xs leading-relaxed text-muted">{rev.clinical_summary}</p>}
              </section>

              <section className="space-y-3 p-5">
                <h2 className="text-xs font-semibold text-muted">Agent analysis</h2>
                <p className="text-sm text-ink">{rev.agent_recommendation || 'Escalated for independent officer decision.'}</p>
                <dl className="space-y-2 border-t border-line pt-3 text-sm">
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Auto-limit</dt>
                    <dd className="font-mono tabular-nums text-ink">{formatInrMinor(rev.auto_limit_minor)}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Risk score</dt>
                    <dd className="font-mono tabular-nums text-ink">{rev.risk_score !== undefined ? rev.risk_score.toFixed(2) : '—'}</dd>
                  </div>
                  <div className="flex justify-between gap-2">
                    <dt className="text-muted">Reason</dt>
                    <dd className="text-right text-ink">{rev.reason ? humanizeReasonCode(rev.reason) : '—'}</dd>
                  </div>
                </dl>
              </section>
            </div>

            {/* Expandable evidence panels */}
            <div className="divide-y divide-line rounded-lg border border-line bg-surface">
              {(
                [
                  { id: 'trace', label: `Rule trace (${rev.rule_trace?.length ?? 0})` },
                  { id: 'similar', label: `Similar past cases (${rev.similar_past_cases?.length ?? 0})` },
                  { id: 'hospital', label: 'Hospital history' },
                ] as const
              ).map((panel) => {
                const isOpen = expanded === panel.id;
                return (
                  <div key={panel.id}>
                    <button
                      type="button"
                      aria-expanded={isOpen}
                      onClick={() => setExpanded(isOpen ? null : panel.id)}
                      className="flex w-full items-center justify-between px-5 py-3.5 text-left text-sm font-semibold text-ink hover:bg-subtle/50"
                    >
                      <span>{panel.label}</span>
                      {isOpen ? <ChevronUp className="h-4 w-4 text-muted" /> : <ChevronDown className="h-4 w-4 text-muted" />}
                    </button>
                    {isOpen && (
                      <div className="border-t border-line px-5 py-4 text-sm">
                        {panel.id === 'trace' && (
                          !rev.rule_trace?.length ? (
                            <p className="text-xs text-muted">No rule trace steps returned.</p>
                          ) : (
                            <ul className="space-y-2">
                              {rev.rule_trace.map((step, i) => (
                                <li key={`${step.rule_id}-${i}`} className="flex items-start justify-between gap-4 text-xs">
                                  <span className="flex items-center gap-2 text-ink">
                                    {step.passed ? (
                                      <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-success" />
                                    ) : (
                                      <XCircle className="h-3.5 w-3.5 shrink-0 text-danger" />
                                    )}
                                    <span className="font-mono">{step.label}</span>
                                  </span>
                                  <span className="font-mono text-muted">
                                    {step.actual ?? ''} {step.expected ? `(expected ${step.expected})` : ''}
                                  </span>
                                </li>
                              ))}
                            </ul>
                          )
                        )}
                        {panel.id === 'similar' && (
                          !rev.similar_past_cases?.length ? (
                            <p className="text-xs text-muted">No similar anonymized cases returned.</p>
                          ) : (
                            <div className="divide-y divide-line">
                              {rev.similar_past_cases.map((s) => (
                                <div key={s.case_ref} className="flex flex-wrap items-center justify-between gap-2 py-2 text-xs">
                                  <span className="font-medium text-ink">{s.procedure} · <span className="font-mono text-muted">{s.case_ref}</span></span>
                                  <span className="flex items-center gap-3">
                                    <StatusLabel tone={preauthDecisionMeta(s.decision).tone} label={preauthDecisionMeta(s.decision).label} />
                                    <span className="font-mono tabular-nums">{formatInrMinor(s.amount_minor)}</span>
                                    <span className="text-muted">{formatDateIst(s.decided_at)}</span>
                                  </span>
                                </div>
                              ))}
                            </div>
                          )
                        )}
                        {panel.id === 'hospital' && (
                          rev.hospital_history ? (
                            <dl className="grid grid-cols-2 gap-4 text-xs sm:grid-cols-4">
                              <div>
                                <dt className="text-muted">Approval rate</dt>
                                <dd className="mt-0.5 font-mono text-sm font-semibold">{rev.hospital_history.approval_rate_percent ?? '—'}%</dd>
                              </div>
                              <div>
                                <dt className="text-muted">Avg claim</dt>
                                <dd className="mt-0.5 font-mono text-sm font-semibold">{formatInrMinor(rev.hospital_history.avg_claim_minor)}</dd>
                              </div>
                              <div>
                                <dt className="text-muted">Cases (90d)</dt>
                                <dd className="mt-0.5 font-mono text-sm font-semibold">{rev.hospital_history.total_cases_90d ?? '—'}</dd>
                              </div>
                              <div>
                                <dt className="text-muted">Open risk flags</dt>
                                <dd className="mt-0.5 font-mono text-sm font-semibold">{rev.hospital_history.open_flags ?? '—'}</dd>
                              </div>
                            </dl>
                          ) : (
                            <p className="text-xs text-muted">No hospital history returned.</p>
                          )
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>

            {/* Independent decision bar */}
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line bg-surface p-5">
              <p className="text-xs text-muted">You decide independently. The agent never makes a final decision on escalated cases.</p>
              <div className="flex flex-wrap items-center gap-2.5">
                <Button variant="success" onClick={() => openDecision('APPROVED')}>Approve</Button>
                <Button variant="primary" onClick={() => openDecision('PARTIALLY_APPROVED')}>Approve with conditions</Button>
                <Button variant="secondary" onClick={() => openDecision('REQUEST_INFO')}>Request info</Button>
                <Button variant="danger" onClick={() => openDecision('REJECTED')}>Reject</Button>
              </div>
            </div>
          </>
        )}
      </div>

      <Modal
        open={Boolean(decisionModal)}
        onClose={() => setDecisionModal(null)}
        title={
          decisionModal === 'APPROVED'
            ? 'Approve request'
            : decisionModal === 'PARTIALLY_APPROVED'
              ? 'Approve with conditions'
              : decisionModal === 'REQUEST_INFO'
                ? 'Request additional information'
                : 'Reject request'
        }
        footer={
          <>
            <Button variant="secondary" onClick={() => setDecisionModal(null)} disabled={submitting}>Cancel</Button>
            <Button
              variant={decisionModal === 'REJECTED' ? 'danger' : decisionModal === 'APPROVED' ? 'success' : 'primary'}
              type="submit"
              form="review-decision-form"
              loading={submitting}
            >
              Confirm decision
            </Button>
          </>
        }
      >
        <form id="review-decision-form" onSubmit={handleSubmitDecision} className="space-y-4">
          {(decisionModal === 'APPROVED' || decisionModal === 'PARTIALLY_APPROVED') && (
            <Field label="Approved amount (INR)" required={decisionModal === 'PARTIALLY_APPROVED'}>
              <Input value={approvedInr} onChange={(e) => setApprovedInr(e.target.value)} inputMode="decimal" className="font-mono" />
            </Field>
          )}
          {decisionModal === 'PARTIALLY_APPROVED' && (
            <div className="space-y-2">
              <span className="block text-sm font-medium text-ink">Conditions</span>
              <div className="flex flex-wrap gap-3 text-xs">
                {CONDITION_OPTIONS.map((cond) => (
                  <label key={cond} className="inline-flex cursor-pointer items-center gap-1.5 text-ink">
                    <input
                      type="checkbox"
                      checked={conditions.includes(cond)}
                      onChange={() => setConditions((p) => (p.includes(cond) ? p.filter((c) => c !== cond) : [...p, cond]))}
                    />
                    {humanizeReasonCode(cond)}
                  </label>
                ))}
              </div>
            </div>
          )}
          {decisionModal === 'REJECTED' && (
            <Field label="Controlled rejection reason" required>
              <Select value={reasonCode} onChange={(e) => setReasonCode(e.target.value)}>
                <option value="">Select reason…</option>
                {REJECTION_REASONS.map((r) => (
                  <option key={r.value} value={r.value}>{r.label}</option>
                ))}
              </Select>
            </Field>
          )}
          <Field
            label={decisionModal === 'REQUEST_INFO' ? 'Details / documents requested' : 'Remarks'}
            required={decisionModal === 'REJECTED' || decisionModal === 'REQUEST_INFO'}
          >
            <Textarea value={remarks} onChange={(e) => setRemarks(e.target.value)} rows={3} placeholder="Clear, plain-language remarks…" />
          </Field>
          <label className="flex cursor-pointer items-center gap-2 text-sm text-ink">
            <input type="checkbox" checked={notifyHospital} onChange={(e) => setNotifyHospital(e.target.checked)} />
            Notify hospital agent immediately
          </label>
          {formError && <p role="alert" className="text-xs font-medium text-danger">{formError}</p>}
        </form>
      </Modal>
    </InsurerLayout>
  );
}
