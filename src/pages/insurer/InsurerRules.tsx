import { Play, Plus, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { ApiError } from '../../api/client';
import { insurerApi } from '../../api/insurer';
import { preauthDecisionMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  Field,
  Input,
  PageIntro,
  Select,
  Skeleton,
  StatusLabel,
  TabBar,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import type {
  EligibilityStatus,
  PreAuthDecisionType,
  PremiumStatus,
  RuleKind,
  RuleSimulationResponse,
  ServiceCategory,
  Threshold,
  Urgency,
} from '../../types/domain';
import { formatDateIst, formatInrMinor, generateUuid, parseInrToMinor } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

type RulesTab = 'editor' | 'simulator' | 'versions' | 'thresholds';

export function InsurerRules() {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const [tab, setTab] = useState<RulesTab>('editor');

  const rulesQuery = useAsyncQuery((signal) => insurerApi.listRules(signal), [], { enabled: tab === 'editor' || tab === 'versions' });
  const thresholdsQuery = useAsyncQuery((signal) => insurerApi.listThresholds(signal), [], { enabled: tab === 'thresholds' });

  // Form-based Rule Editor state (matches Backend Schema §9)
  const [ruleId, setRuleId] = useState('');
  const [ruleName, setRuleName] = useState('');
  const [ruleKind, setRuleKind] = useState<RuleKind>('PREAUTH');
  const [plans, setPlans] = useState('GOLD, SILVER');
  const [categories, setCategories] = useState('INPATIENT');
  const [conditions, setConditions] = useState<string[]>([
    "eligibility.status == 'ACTIVE'",
    "eligibility.premium_status == 'PAID'",
    'hospital.network == true',
    'request.estimated_amount_minor <= thresholds.auto_limit',
    'risk.score < 0.30',
  ]);
  const [decision, setDecision] = useState<PreAuthDecisionType>('APPROVED');
  const [elseDecision, setElseDecision] = useState<PreAuthDecisionType>('NEEDS_REVIEW');
  const [validityHours, setValidityHours] = useState('72');
  const [savingRule, setSavingRule] = useState(false);

  // Simulator state
  const [simPlan, setSimPlan] = useState('GOLD');
  const [simCat, setSimCat] = useState<ServiceCategory>('INPATIENT');
  const [simUrgency, setSimUrgency] = useState<Urgency>('URGENT');
  const [simElig, setSimElig] = useState<EligibilityStatus>('ACTIVE');
  const [simPrem, setSimPrem] = useState<PremiumStatus>('PAID');
  const [simNetwork, setSimNetwork] = useState(true);
  const [simEstimateInr, setSimEstimateInr] = useState('150000');
  const [simRisk, setSimRisk] = useState('0.18');
  const [simPast, setSimPast] = useState(false);
  const [simLoading, setSimLoading] = useState(false);
  const [simResult, setSimResult] = useState<RuleSimulationResponse | null>(null);
  const [simError, setSimError] = useState<ApiError | null>(null);

  // Version diff selection
  const [selectedRuleForDiff, setSelectedRuleForDiff] = useState<string>('');

  // Thresholds editor
  const [thresholds, setThresholds] = useState<Threshold[]>([]);
  const [savingThresholds, setSavingThresholds] = useState(false);

  useEffect(() => {
    if (thresholdsQuery.data) setThresholds(thresholdsQuery.data);
  }, [thresholdsQuery.data]);

  const handleSaveRule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ruleId.trim() || !ruleName.trim()) {
      pushToast({ tone: 'warning', title: 'Enter both Rule ID and name' });
      return;
    }
    setSavingRule(true);
    try {
      await insurerApi.createRule({
        rule_id: ruleId.trim(),
        name: ruleName.trim(),
        kind: ruleKind,
        is_active: false,
        applies_to: {
          plans: plans.split(',').map((s) => s.trim()).filter(Boolean),
          service_category: categories.split(',').map((s) => s.trim()).filter(Boolean),
        },
        conditions: conditions.map((c) => c.trim()).filter(Boolean),
        outcome: { decision, validity_hours: Number(validityHours) || 72, else: elseDecision },
      });
      pushToast({ tone: 'success', title: 'Rule draft submitted', detail: 'Requires second approver (maker-checker) before activation.' });
      setRuleId('');
      setRuleName('');
      rulesQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Could not save rule', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSavingRule(false);
    }
  };

  const handleApproveVersion = async (targetRuleId: string, definition: Record<string, unknown>) => {
    try {
      await insurerApi.publishRuleVersion(targetRuleId, { definition, status: 'ACTIVE', approval_note: 'Approved via maker-checker console' });
      pushToast({ tone: 'success', title: 'Rule version published' });
      rulesQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Publish failed', detail: err instanceof ApiError ? err.message : undefined });
    }
  };

  const handleSimulate = async (e: React.FormEvent) => {
    e.preventDefault();
    setSimError(null);
    setSimResult(null);
    setSimLoading(true);
    try {
      const res = await insurerApi.simulateRules({
        plan: simPlan.trim(),
        service_category: simCat,
        urgency: simUrgency,
        eligibility_status: simElig,
        premium_status: simPrem,
        network_hospital: simNetwork,
        estimated_amount_minor: parseInrToMinor(simEstimateInr) ?? 0,
        risk_score: Number(simRisk) || 0,
        use_past_anonymized: simPast,
      });
      setSimResult(res);
    } catch (err) {
      setSimError(err instanceof ApiError ? err : new ApiError({ code: 'UNKNOWN', status: 0, requestId: 'local', endpoint: 'POST /rules/simulate' }));
    } finally {
      setSimLoading(false);
    }
  };

  const addThresholdRow = () => {
    setThresholds((prev) => [
      ...prev,
      {
        id: generateUuid(),
        plan_id: 'GOLD',
        service_category: 'INPATIENT',
        urgency: 'EMERGENCY',
        auto_approve_limit_minor: 25000000,
        risk_score_max: 0.3,
      },
    ]);
  };

  const handleSaveThresholds = async () => {
    setSavingThresholds(true);
    try {
      await insurerApi.updateThresholds(thresholds);
      pushToast({ tone: 'success', title: 'Thresholds updated' });
      thresholdsQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Save failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSavingThresholds(false);
    }
  };

  const rules = rulesQuery.data ?? [];
  const diffRule = rules.find((r) => r.rule_id === selectedRuleForDiff) || rules[0];

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.rules') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.rules')}
          description="Plain-language coverage and pre-authorization rule builder, dry-run simulator, maker-checker versions, and auto-approval limits."
        />

        <TabBar
          ariaLabel="Rules sections"
          value={tab}
          onChange={setTab}
          tabs={[
            { value: 'editor', label: 'Rule editor' },
            { value: 'simulator', label: 'Simulator' },
            { value: 'versions', label: 'Version history' },
            { value: 'thresholds', label: 'Thresholds' },
          ]}
        />

        {tab === 'editor' && (
          <div className="grid gap-6 lg:grid-cols-12">
            <form onSubmit={handleSaveRule} className="space-y-4 rounded-lg border border-line bg-surface p-5 lg:col-span-6">
              <div>
                <h2 className="text-sm font-semibold text-ink">New rule draft (maker-checker)</h2>
                <p className="mt-0.5 text-xs text-muted">Drafts require a second approver before becoming active in the deterministic engine.</p>
              </div>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Rule ID" required><Input value={ruleId} onChange={(e) => setRuleId(e.target.value)} placeholder="auto_approve_standard" className="font-mono text-xs" /></Field>
                <Field label="Kind">
                  <Select value={ruleKind} onChange={(e) => setRuleKind(e.target.value as RuleKind)}>
                    <option value="PREAUTH">Pre-authorization</option>
                    <option value="COVERAGE">Coverage</option>
                    <option value="ESCALATION">Escalation</option>
                  </Select>
                </Field>
              </div>
              <Field label="Rule name" required><Input value={ruleName} onChange={(e) => setRuleName(e.target.value)} placeholder="Standard inpatient auto-approval" /></Field>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Applies to plans"><Input value={plans} onChange={(e) => setPlans(e.target.value)} className="font-mono text-xs" /></Field>
                <Field label="Service categories"><Input value={categories} onChange={(e) => setCategories(e.target.value)} className="font-mono text-xs" /></Field>
              </div>

              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-sm font-medium text-ink">All conditions must match</span>
                  <button
                    type="button"
                    onClick={() => setConditions((p) => [...p, ''])}
                    className="inline-flex items-center gap-1 text-xs font-medium text-primary hover:underline"
                  >
                    <Plus className="h-3.5 w-3.5" /> Add condition
                  </button>
                </div>
                {conditions.map((cond, idx) => (
                  <div key={idx} className="flex items-center gap-2">
                    <Input
                      value={cond}
                      onChange={(e) => setConditions((p) => p.map((c, i) => (i === idx ? e.target.value : c)))}
                      className="font-mono text-xs"
                    />
                    <button
                      type="button"
                      aria-label="Remove condition"
                      onClick={() => setConditions((p) => p.filter((_, i) => i !== idx))}
                      className="flex h-9 w-9 shrink-0 items-center justify-center rounded text-muted hover:bg-subtle hover:text-danger"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                ))}
              </div>

              <div className="grid grid-cols-3 gap-3">
                <Field label="Outcome">
                  <Select value={decision} onChange={(e) => setDecision(e.target.value as PreAuthDecisionType)}>
                    <option value="APPROVED">Approved</option>
                    <option value="NEEDS_REVIEW">Needs review</option>
                    <option value="REJECTED">Rejected</option>
                  </Select>
                </Field>
                <Field label="Else">
                  <Select value={elseDecision} onChange={(e) => setElseDecision(e.target.value as PreAuthDecisionType)}>
                    <option value="NEEDS_REVIEW">Needs review</option>
                    <option value="REJECTED">Rejected</option>
                  </Select>
                </Field>
                <Field label="Validity (hrs)"><Input type="number" min={1} value={validityHours} onChange={(e) => setValidityHours(e.target.value)} className="font-mono" /></Field>
              </div>

              <Button variant="primary" type="submit" loading={savingRule}>Submit draft</Button>
            </form>

            <div className="space-y-4 lg:col-span-6">
              <h2 className="text-sm font-semibold text-ink">Configured rule sets</h2>
              {rulesQuery.status === 'loading' ? (
                <Skeleton className="h-56 rounded-lg" />
              ) : rulesQuery.status === 'error' && rulesQuery.error ? (
                <ApiErrorPanel compact error={rulesQuery.error} onRetry={rulesQuery.refetch} />
              ) : rules.length === 0 ? (
                <EmptyStatePanel compact title="No rule sets returned" description="Create a draft rule on the left or wait for GET /rules to connect." />
              ) : (
                <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                  {rules.map((r) => (
                    <div key={r.rule_id} className="space-y-1.5 p-4">
                      <div className="flex items-center justify-between gap-2">
                        <p className="text-sm font-semibold text-ink">{r.name}</p>
                        <StatusLabel tone={r.is_active ? 'success' : 'neutral'} label={r.is_active ? `Active · v${r.current_version ?? 1}` : 'Inactive'} />
                      </div>
                      <p className="font-mono text-xs text-muted">{r.rule_id} · {r.kind}</p>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}

        {tab === 'simulator' && (
          <div className="grid gap-6 lg:grid-cols-12">
            <form onSubmit={handleSimulate} className="space-y-4 rounded-lg border border-line bg-surface p-5 lg:col-span-6">
              <h2 className="text-sm font-semibold text-ink">Dry-run simulator</h2>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Plan"><Input value={simPlan} onChange={(e) => setSimPlan(e.target.value)} className="font-mono" /></Field>
                <Field label="Service category">
                  <Select value={simCat} onChange={(e) => setSimCat(e.target.value as ServiceCategory)}>
                    <option value="INPATIENT">Inpatient</option>
                    <option value="ICU">ICU</option>
                    <option value="DAYCARE">Daycare</option>
                    <option value="MATERNITY">Maternity</option>
                  </Select>
                </Field>
                <Field label="Urgency">
                  <Select value={simUrgency} onChange={(e) => setSimUrgency(e.target.value as Urgency)}>
                    <option value="EMERGENCY">Emergency</option>
                    <option value="URGENT">Urgent</option>
                    <option value="PLANNED">Planned</option>
                  </Select>
                </Field>
                <Field label="Eligibility status">
                  <Select value={simElig} onChange={(e) => setSimElig(e.target.value as EligibilityStatus)}>
                    <option value="ACTIVE">Active</option>
                    <option value="GRACE_PERIOD">Grace period</option>
                    <option value="LAPSED">Lapsed</option>
                  </Select>
                </Field>
                <Field label="Premium status">
                  <Select value={simPrem} onChange={(e) => setSimPrem(e.target.value as PremiumStatus)}>
                    <option value="PAID">Paid</option>
                    <option value="GRACE">Grace</option>
                    <option value="OVERDUE">Overdue</option>
                  </Select>
                </Field>
                <Field label="Estimated cost (INR)"><Input value={simEstimateInr} onChange={(e) => setSimEstimateInr(e.target.value)} className="font-mono" /></Field>
                <Field label="Risk score (0–1)"><Input value={simRisk} onChange={(e) => setSimRisk(e.target.value)} className="font-mono" /></Field>
              </div>
              <label className="flex cursor-pointer items-center gap-2 text-sm text-ink">
                <input type="checkbox" checked={simNetwork} onChange={(e) => setSimNetwork(e.target.checked)} />
                In-network hospital
              </label>
              <label className="flex cursor-pointer items-center gap-2 text-sm text-ink">
                <input type="checkbox" checked={simPast} onChange={(e) => setSimPast(e.target.checked)} />
                Also evaluate shift against past anonymized cases
              </label>
              <Button variant="primary" type="submit" loading={simLoading} icon={<Play className="h-4 w-4" aria-hidden="true" />}>
                Run simulation
              </Button>
            </form>

            <div className="lg:col-span-6">
              {simError ? (
                <ApiErrorPanel error={simError} onRetry={() => void handleSimulate({ preventDefault: () => {} } as React.FormEvent)} />
              ) : !simResult ? (
                <EmptyStatePanel title="No simulation run yet" description="Configure a sample request and click Run simulation to call POST /rules/simulate." />
              ) : (
                <div className="space-y-4 rounded-lg border border-line bg-surface p-5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-sm font-semibold text-ink">Simulated outcome</h3>
                    <StatusLabel tone={preauthDecisionMeta(simResult.decision).tone} label={preauthDecisionMeta(simResult.decision).label} />
                  </div>
                  {simResult.batch_summary && (
                    <dl className="grid grid-cols-2 gap-3 border-t border-line pt-3 text-xs sm:grid-cols-4">
                      <div><dt className="text-muted">Tested</dt><dd className="font-mono text-sm font-semibold">{simResult.batch_summary.total_tested}</dd></div>
                      <div><dt className="text-muted">Would approve</dt><dd className="font-mono text-sm font-semibold text-success">{simResult.batch_summary.would_approve}</dd></div>
                      <div><dt className="text-muted">Would review</dt><dd className="font-mono text-sm font-semibold text-warning">{simResult.batch_summary.would_review}</dd></div>
                      <div><dt className="text-muted">Changed</dt><dd className="font-mono text-sm font-semibold">{simResult.batch_summary.changed_count}</dd></div>
                    </dl>
                  )}
                </div>
              )}
            </div>
          </div>
        )}

        {tab === 'versions' && (
          rulesQuery.status === 'error' && rulesQuery.error ? (
            <ApiErrorPanel error={rulesQuery.error} onRetry={rulesQuery.refetch} />
          ) : rules.length === 0 ? (
            <EmptyStatePanel title="No rule versions available" description="Select a rule set once returned by GET /rules to inspect versions and approve pending drafts." />
          ) : (
            <div className="space-y-4">
              <Select value={diffRule?.rule_id || ''} onChange={(e) => setSelectedRuleForDiff(e.target.value)} className="max-w-xs">
                {rules.map((r) => (
                  <option key={r.rule_id} value={r.rule_id}>{r.name} ({r.rule_id})</option>
                ))}
              </Select>
              <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                {(diffRule?.versions ?? []).length === 0 ? (
                  <p className="p-5 text-sm text-muted">No version history attached to this rule set.</p>
                ) : (
                  (diffRule?.versions ?? []).map((v) => (
                    <div key={v.version} className="space-y-2 p-5">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="font-mono text-sm font-semibold text-ink">
                          v{v.version} · {v.status}
                        </span>
                        <div className="flex items-center gap-3 text-xs text-muted">
                          <span>By {v.created_by || '—'} · {formatDateIst(v.created_at)}</span>
                          {v.status === 'PENDING_APPROVAL' && diffRule && (
                            <Button variant="primary" size="sm" onClick={() => void handleApproveVersion(diffRule.rule_id, v.definition)}>
                              Approve & publish
                            </Button>
                          )}
                        </div>
                      </div>
                      <pre className="overflow-x-auto rounded bg-canvas p-3 font-mono text-xs text-ink">
                        {JSON.stringify(v.definition, null, 2)}
                      </pre>
                    </div>
                  ))
                )}
              </div>
            </div>
          )
        )}

        {tab === 'thresholds' && (
          <div className="space-y-4">
            {thresholdsQuery.status === 'error' && thresholdsQuery.error && (
              <ApiErrorPanel compact error={thresholdsQuery.error} onRetry={thresholdsQuery.refetch} />
            )}
            <div className="flex items-center justify-between">
              <p className="text-sm text-muted">Auto-approval limits by plan, service category, and urgency (stored as integer paise).</p>
              <div className="flex items-center gap-2">
                <Button variant="secondary" size="sm" onClick={addThresholdRow} icon={<Plus className="h-3.5 w-3.5" aria-hidden="true" />}>Add row</Button>
                <Button variant="primary" size="sm" loading={savingThresholds} onClick={() => void handleSaveThresholds()}>{t('common.save')}</Button>
              </div>
            </div>
            {thresholds.length === 0 ? (
              <EmptyStatePanel compact title="No thresholds loaded" description="Add a threshold row to submit via PUT /thresholds." />
            ) : (
              <div className="overflow-x-auto rounded-lg border border-line bg-surface">
                <table className="w-full min-w-[700px] border-collapse text-left text-sm">
                  <thead className="bg-canvas/70 text-xs font-medium text-muted">
                    <tr className="border-b border-line">
                      <th className="px-4 py-2.5">Plan</th>
                      <th className="px-4 py-2.5">Category</th>
                      <th className="px-4 py-2.5">Urgency</th>
                      <th className="px-4 py-2.5">Auto-approve limit (INR)</th>
                      <th className="px-4 py-2.5">Max risk score</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {thresholds.map((th, idx) => (
                      <tr key={th.id}>
                        <td className="px-4 py-2.5">
                          <Input
                            value={th.plan_id}
                            onChange={(e) => setThresholds((p) => p.map((r, i) => (i === idx ? { ...r, plan_id: e.target.value } : r)))}
                            className="font-mono text-xs"
                          />
                        </td>
                        <td className="px-4 py-2.5">
                          <Select
                            value={th.service_category}
                            onChange={(e) => setThresholds((p) => p.map((r, i) => (i === idx ? { ...r, service_category: e.target.value as ServiceCategory } : r)))}
                          >
                            <option value="INPATIENT">Inpatient</option>
                            <option value="ICU">ICU</option>
                            <option value="DAYCARE">Daycare</option>
                            <option value="MATERNITY">Maternity</option>
                          </Select>
                        </td>
                        <td className="px-4 py-2.5">
                          <Select
                            value={th.urgency}
                            onChange={(e) => setThresholds((p) => p.map((r, i) => (i === idx ? { ...r, urgency: e.target.value as Urgency } : r)))}
                          >
                            <option value="EMERGENCY">Emergency</option>
                            <option value="URGENT">Urgent</option>
                            <option value="PLANNED">Planned</option>
                          </Select>
                        </td>
                        <td className="px-4 py-2.5">
                          <Input
                            type="number"
                            value={Math.round(th.auto_approve_limit_minor / 100)}
                            onChange={(e) =>
                              setThresholds((p) =>
                                p.map((r, i) => (i === idx ? { ...r, auto_approve_limit_minor: (Number(e.target.value) || 0) * 100 } : r)),
                              )
                            }
                            className="font-mono text-xs"
                          />
                          <span className="mt-0.5 block font-mono text-[11px] text-muted">{formatInrMinor(th.auto_approve_limit_minor)}</span>
                        </td>
                        <td className="px-4 py-2.5">
                          <Input
                            type="number"
                            step="0.05"
                            min={0}
                            max={1}
                            value={th.risk_score_max}
                            onChange={(e) =>
                              setThresholds((p) =>
                                p.map((r, i) => (i === idx ? { ...r, risk_score_max: Number(e.target.value) || 0 } : r)),
                              )
                            }
                            className="w-24 font-mono text-xs"
                          />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        )}
      </div>
    </InsurerLayout>
  );
}
