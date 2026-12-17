import { Plus, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { ApiError } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { EndpointContractTable } from '../../components/domain/EndpointContractTable';
import {
  ApiErrorPanel,
  Button,
  Field,
  Input,
  PageIntro,
  Select,
  Skeleton,
  TabBar,
} from '../../components/ui/Primitives';
import { useAuth } from '../../context/AuthContext';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import type { EscalationPolicyRule, NotificationChannel, Severity } from '../../types/domain';
import { HospitalLayout } from './HospitalLayout';

type SettingsTab = 'policy' | 'rosters' | 'roles' | 'integrations';

const CHANNELS: NotificationChannel[] = ['PUSH', 'SMS', 'WHATSAPP', 'EMAIL', 'CALL'];

const RBAC_MATRIX = [
  { role: 'ADMISSION_CLERK', perms: 'Create cases, scan policy cards, record consent, upload documents, re-verify' },
  { role: 'BILLING_EXEC', perms: 'All clerk permissions plus pre-authorization, emergency override, resolve escalations, analytics' },
  { role: 'HOSPITAL_ADMIN', perms: 'All permissions plus escalation policy, on-call rosters, integrations, and audit trail' },
  { role: 'AUDITOR', perms: 'Read-only access to cases and append-only audit trail' },
];

export function HospitalSettings() {
  const { t, largeText, setLargeText, highContrast, setHighContrast, idleLockMinutes, setIdleLockMinutes } = usePreferences();
  const { hasDeskPin, saveDeskPin, session } = useAuth();
  const { pushToast } = useToast();

  const [tab, setTab] = useState<SettingsTab>('policy');
  const [rules, setRules] = useState<EscalationPolicyRule[]>([]);
  const [savingPolicy, setSavingPolicy] = useState(false);

  // Roster creation form
  const [rosterName, setRosterName] = useState('');
  const [rosterRole, setRosterRole] = useState('BILLING_EXEC');
  const [quietStart, setQuietStart] = useState('22:00');
  const [quietEnd, setQuietEnd] = useState('07:00');
  const [memberName, setMemberName] = useState('');
  const [memberShiftStart, setMemberShiftStart] = useState('20:00');
  const [memberShiftEnd, setMemberShiftEnd] = useState('08:00');
  const [backupContact, setBackupContact] = useState('');
  const [savingRoster, setSavingRoster] = useState(false);

  // Desk PIN
  const [pinDraft, setPinDraft] = useState('');

  const policyQuery = useAsyncQuery((signal) => hospitalApi.getEscalationPolicy(signal), [], { enabled: tab === 'policy' });
  const rostersQuery = useAsyncQuery((signal) => hospitalApi.listOncallRosters(signal), [], { enabled: tab === 'rosters' });

  useEffect(() => {
    if (policyQuery.data) setRules(policyQuery.data);
  }, [policyQuery.data]);

  const addRule = () => {
    const next: EscalationPolicyRule = {
      rule_id: `esc_rule_${rules.length + 1}`,
      version: 1,
      when: { all: [{ field: 'preauth.estimated_amount_minor', op: '>', value: 50000000 }] },
      action: { route_to: 'BILLING_EXEC', severity: 'HIGH', sla_minutes: 30, channels: ['PUSH', 'SMS'], respect_quiet_hours: false },
    };
    setRules((prev) => [...prev, next]);
  };

  const toggleChannel = (idx: number, ch: NotificationChannel) => {
    setRules((prev) =>
      prev.map((r, i) => {
        if (i !== idx) return r;
        const exists = r.action.channels.includes(ch);
        return {
          ...r,
          action: {
            ...r.action,
            channels: exists ? r.action.channels.filter((c) => c !== ch) : [...r.action.channels, ch],
          },
        };
      }),
    );
  };

  const handleSavePolicy = async () => {
    setSavingPolicy(true);
    try {
      await hospitalApi.updateEscalationPolicy(rules);
      pushToast({ tone: 'success', title: 'Escalation policy saved' });
      policyQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Save failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSavingPolicy(false);
    }
  };

  const handleSaveRoster = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!rosterName.trim()) return;
    setSavingRoster(true);
    try {
      await hospitalApi.saveOncallRoster({
        name: rosterName.trim(),
        role: rosterRole,
        timezone: 'Asia/Kolkata',
        quiet_hours: { start: quietStart, end: quietEnd },
        members: memberName.trim()
          ? [
              {
                user_id: memberName.trim(),
                full_name: memberName.trim(),
                priority: 1,
                shift_start: memberShiftStart,
                shift_end: memberShiftEnd,
                channels: ['PUSH', 'SMS'],
                backup_contact: backupContact.trim() || undefined,
              },
            ]
          : [],
      });
      pushToast({ tone: 'success', title: 'On-call roster saved' });
      setRosterName('');
      setMemberName('');
      setBackupContact('');
      rostersQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Could not save roster', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSavingRoster(false);
    }
  };

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.settings') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.settings')}
          description="Escalation policy rules, on-call rosters, desk preferences, and backend API handoff contracts."
        />

        <TabBar
          ariaLabel="Settings sections"
          value={tab}
          onChange={setTab}
          tabs={[
            { value: 'policy', label: 'Escalation policy' },
            { value: 'rosters', label: 'On-call rosters' },
            { value: 'roles', label: 'Users, roles & desk' },
            { value: 'integrations', label: 'Integrations & API' },
          ]}
        />

        {tab === 'policy' && (
          <div className="space-y-4">
            {policyQuery.status === 'loading' && <Skeleton className="h-40 w-full rounded-lg" />}
            {policyQuery.status === 'error' && policyQuery.error && (
              <ApiErrorPanel compact error={policyQuery.error} onRetry={policyQuery.refetch} />
            )}

            <div className="flex items-center justify-between">
              <p className="text-sm text-muted">Define conditions, severity, SLA window, channels, and quiet hours.</p>
              <div className="flex items-center gap-2">
                <Button variant="secondary" size="sm" onClick={addRule} icon={<Plus className="h-3.5 w-3.5" aria-hidden="true" />}>
                  Add rule
                </Button>
                <Button variant="primary" size="sm" loading={savingPolicy} onClick={() => void handleSavePolicy()}>
                  {t('common.save')}
                </Button>
              </div>
            </div>

            {rules.length === 0 ? (
              <div className="rounded-lg border border-line bg-surface p-6 text-sm text-muted">
                No escalation rules loaded. Click <strong>Add rule</strong> to draft one and send via <code className="font-mono">PUT /settings/escalation-policy</code>.
              </div>
            ) : (
              <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                {rules.map((rule, idx) => (
                  <div key={`${rule.rule_id}-${idx}`} className="space-y-4 p-5">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <Input
                        value={rule.rule_id}
                        onChange={(e) => setRules((p) => p.map((r, i) => (i === idx ? { ...r, rule_id: e.target.value } : r)))}
                        className="w-56 font-mono text-xs"
                        aria-label="Rule ID"
                      />
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => setRules((p) => p.filter((_, i) => i !== idx))}
                        icon={<Trash2 className="h-3.5 w-3.5" aria-hidden="true" />}
                      >
                        Remove
                      </Button>
                    </div>
                    <div className="grid gap-3 sm:grid-cols-3">
                      <Field label="Condition field">
                        <Input
                          value={rule.when.all[0]?.field || ''}
                          onChange={(e) =>
                            setRules((p) =>
                              p.map((r, i) =>
                                i === idx
                                  ? { ...r, when: { all: [{ ...(r.when.all[0] || { op: '==', value: '' }), field: e.target.value }] } }
                                  : r,
                              ),
                            )
                          }
                          className="font-mono text-xs"
                        />
                      </Field>
                      <Field label="Operator">
                        <Select
                          value={rule.when.all[0]?.op || '=='}
                          onChange={(e) =>
                            setRules((p) =>
                              p.map((r, i) =>
                                i === idx
                                  ? { ...r, when: { all: [{ ...(r.when.all[0] || { field: '', value: '' }), op: e.target.value as '==' }] } }
                                  : r,
                              ),
                            )
                          }
                        >
                          <option value="==">equals (==)</option>
                          <option value="!=">not equals (!=)</option>
                          <option value=">">greater than (&gt;)</option>
                          <option value=">=">at least (&gt;=)</option>
                          <option value="<">less than (&lt;)</option>
                        </Select>
                      </Field>
                      <Field label="Value">
                        <Input
                          value={String(rule.when.all[0]?.value ?? '')}
                          onChange={(e) =>
                            setRules((p) =>
                              p.map((r, i) =>
                                i === idx
                                  ? { ...r, when: { all: [{ ...(r.when.all[0] || { field: '', op: '==' }), value: e.target.value }] } }
                                  : r,
                              ),
                            )
                          }
                          className="font-mono text-xs"
                        />
                      </Field>
                    </div>
                    <div className="grid gap-3 sm:grid-cols-3">
                      <Field label="Route to role">
                        <Select
                          value={rule.action.route_to}
                          onChange={(e) =>
                            setRules((p) => p.map((r, i) => (i === idx ? { ...r, action: { ...r.action, route_to: e.target.value } } : r)))
                          }
                        >
                          <option value="BILLING_EXEC">Billing / TPA Executive</option>
                          <option value="HOSPITAL_ADMIN">Hospital Admin</option>
                          <option value="ADMISSION_CLERK">Admission Clerk</option>
                          <option value="CLAIMS_OFFICER">On-Call Officer</option>
                        </Select>
                      </Field>
                      <Field label="Severity">
                        <Select
                          value={rule.action.severity}
                          onChange={(e) =>
                            setRules((p) =>
                              p.map((r, i) => (i === idx ? { ...r, action: { ...r.action, severity: e.target.value as Severity } } : r)),
                            )
                          }
                        >
                          <option value="LOW">Low</option>
                          <option value="MEDIUM">Medium</option>
                          <option value="HIGH">High</option>
                          <option value="CRITICAL">Critical</option>
                        </Select>
                      </Field>
                      <Field label="SLA (minutes)">
                        <Input
                          type="number"
                          min={5}
                          value={rule.action.sla_minutes}
                          onChange={(e) =>
                            setRules((p) =>
                              p.map((r, i) => (i === idx ? { ...r, action: { ...r.action, sla_minutes: Number(e.target.value) || 15 } } : r)),
                            )
                          }
                          className="font-mono"
                        />
                      </Field>
                    </div>
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="flex flex-wrap items-center gap-3 text-xs">
                        {CHANNELS.map((ch) => (
                          <label key={ch} className="inline-flex cursor-pointer items-center gap-1.5 text-ink">
                            <input
                              type="checkbox"
                              checked={rule.action.channels.includes(ch)}
                              onChange={() => toggleChannel(idx, ch)}
                            />
                            {ch}
                          </label>
                        ))}
                      </div>
                      <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-ink">
                        <input
                          type="checkbox"
                          checked={rule.action.respect_quiet_hours}
                          onChange={(e) =>
                            setRules((p) =>
                              p.map((r, i) =>
                                i === idx ? { ...r, action: { ...r.action, respect_quiet_hours: e.target.checked } } : r,
                              ),
                            )
                          }
                        />
                        Respect quiet hours
                      </label>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {tab === 'rosters' && (
          <div className="grid gap-6 lg:grid-cols-12">
            <form onSubmit={handleSaveRoster} className="space-y-4 rounded-lg border border-line bg-surface p-5 lg:col-span-5">
              <h2 className="text-sm font-semibold text-ink">Create or update roster</h2>
              <Field label="Roster name" required>
                <Input value={rosterName} onChange={(e) => setRosterName(e.target.value)} placeholder="e.g. Night TPA rotation" />
              </Field>
              <Field label="Role">
                <Select value={rosterRole} onChange={(e) => setRosterRole(e.target.value)}>
                  <option value="BILLING_EXEC">Billing / TPA Executive</option>
                  <option value="HOSPITAL_ADMIN">Hospital Admin</option>
                </Select>
              </Field>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Quiet hours start">
                  <Input type="time" value={quietStart} onChange={(e) => setQuietStart(e.target.value)} />
                </Field>
                <Field label="Quiet hours end">
                  <Input type="time" value={quietEnd} onChange={(e) => setQuietEnd(e.target.value)} />
                </Field>
              </div>
              <Field label="Primary responder ID / name">
                <Input value={memberName} onChange={(e) => setMemberName(e.target.value)} placeholder="User ID or staff name" />
              </Field>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Shift start">
                  <Input type="time" value={memberShiftStart} onChange={(e) => setMemberShiftStart(e.target.value)} />
                </Field>
                <Field label="Shift end">
                  <Input type="time" value={memberShiftEnd} onChange={(e) => setMemberShiftEnd(e.target.value)} />
                </Field>
              </div>
              <Field label="Backup contact">
                <Input value={backupContact} onChange={(e) => setBackupContact(e.target.value)} placeholder="Backup responder" />
              </Field>
              <Button variant="primary" type="submit" loading={savingRoster}>
                Save roster
              </Button>
            </form>

            <div className="space-y-4 lg:col-span-7">
              {rostersQuery.status === 'loading' ? (
                <Skeleton className="h-40 rounded-lg" />
              ) : rostersQuery.status === 'error' && rostersQuery.error ? (
                <ApiErrorPanel error={rostersQuery.error} onRetry={rostersQuery.refetch} />
              ) : !rostersQuery.data || rostersQuery.data.length === 0 ? (
                <div className="rounded-lg border border-line bg-surface p-6 text-sm text-muted">
                  No on-call rosters returned yet.
                </div>
              ) : (
                <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                  {rostersQuery.data.map((r) => (
                    <div key={r.id} className="space-y-2 p-5">
                      <div className="flex items-center justify-between gap-2">
                        <h3 className="text-sm font-semibold text-ink">{r.name}</h3>
                        <span className="font-mono text-xs text-muted">{r.role} · {r.timezone}</span>
                      </div>
                      {r.quiet_hours && (
                        <p className="text-xs text-muted">
                          Quiet hours: {r.quiet_hours.start} – {r.quiet_hours.end} (bypassed for Emergency/Critical)
                        </p>
                      )}
                      <div className="divide-y divide-line pt-1 text-xs">
                        {r.members.map((m, i) => (
                          <div key={i} className="flex items-center justify-between py-1.5">
                            <span className="font-medium text-ink">
                              P{m.priority} · {m.full_name || m.user_id}
                            </span>
                            <span className="font-mono text-muted">
                              {m.shift_start}–{m.shift_end}
                            </span>
                          </div>
                        ))}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}

        {tab === 'roles' && (
          <div className="grid gap-6 lg:grid-cols-12">
            <div className="rounded-lg border border-line bg-surface p-5 lg:col-span-7">
              <h2 className="text-sm font-semibold text-ink">Role-based access permissions</h2>
              <p className="mt-1 text-xs text-muted">Current role: {session?.role.replace(/_/g, ' ')}. Enforced server-side via OIDC JWT claims.</p>
              <div className="mt-4 divide-y divide-line">
                {RBAC_MATRIX.map((row) => (
                  <div key={row.role} className="py-3">
                    <p className="font-mono text-xs font-semibold text-ink">{row.role}</p>
                    <p className="mt-0.5 text-xs text-muted">{row.perms}</p>
                  </div>
                ))}
              </div>
            </div>

            <div className="space-y-5 rounded-lg border border-line bg-surface p-5 lg:col-span-5">
              <h2 className="text-sm font-semibold text-ink">Accessibility & shared desk</h2>
              <label className="flex cursor-pointer items-center justify-between gap-3 text-sm text-ink">
                <span>Large-text mode</span>
                <input type="checkbox" checked={largeText} onChange={(e) => setLargeText(e.target.checked)} className="h-4 w-4" />
              </label>
              <label className="flex cursor-pointer items-center justify-between gap-3 text-sm text-ink">
                <span>High-contrast mode</span>
                <input type="checkbox" checked={highContrast} onChange={(e) => setHighContrast(e.target.checked)} className="h-4 w-4" />
              </label>
              <Field label="Auto-lock desk after inactivity">
                <Select value={String(idleLockMinutes)} onChange={(e) => setIdleLockMinutes(Number(e.target.value))}>
                  <option value="5">5 minutes</option>
                  <option value="15">15 minutes</option>
                  <option value="30">30 minutes</option>
                  <option value="0">Disabled</option>
                </Select>
              </Field>
              <div className="space-y-2 border-t border-line pt-4">
                <Field label={hasDeskPin ? 'Update quick unlock PIN' : 'Set quick unlock PIN'} hint="Stored locally on this browser for shared-desk lock.">
                  <div className="flex gap-2">
                    <Input
                      type="password"
                      inputMode="numeric"
                      maxLength={8}
                      value={pinDraft}
                      onChange={(e) => setPinDraft(e.target.value.replace(/\D/g, ''))}
                      placeholder="4–8 digits"
                    />
                    <Button
                      variant="secondary"
                      disabled={pinDraft.length < 4}
                      onClick={() => {
                        saveDeskPin(pinDraft);
                        setPinDraft('');
                        pushToast({ tone: 'success', title: 'Desk PIN saved locally' });
                      }}
                    >
                      Save
                    </Button>
                  </div>
                </Field>
              </div>
            </div>
          </div>
        )}

        {tab === 'integrations' && <EndpointContractTable serviceFilter="hospital" />}
      </div>
    </HospitalLayout>
  );
}
