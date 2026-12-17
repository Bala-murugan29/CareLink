import { CheckCircle2, RefreshCw } from 'lucide-react';
import { useMemo, useState } from 'react';
import { Link } from 'react-router-dom';
import { ApiError } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { SlaCountdown } from '../../components/domain/SlaCountdown';
import { severityMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  ConfirmReasonModal,
  EmptyStatePanel,
  PageIntro,
  SegmentedControl,
  Skeleton,
  StatusLabel,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useNow } from '../../hooks/useAsyncQuery';
import type { Escalation } from '../../types/domain';
import { humanizeReasonCode } from '../../utils/format';
import { HospitalLayout } from './HospitalLayout';

export function HospitalEscalations() {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const now = useNow(1000, true);

  const [filter, setFilter] = useState<'OPEN' | 'ALL'>('OPEN');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [actionMode, setActionMode] = useState<'RESOLVE' | 'REASSIGN' | 'REQUEST_INFO' | null>(null);
  const [actionLoading, setActionLoading] = useState(false);

  const casesQuery = useAsyncQuery(
    (signal) => hospitalApi.listCases({ status: filter === 'OPEN' ? 'ESCALATED' : undefined, signal }),
    [filter],
  );

  const escalations = useMemo<Escalation[]>(() => {
    const list: Escalation[] = [];
    (casesQuery.data ?? []).forEach((c) => {
      if (c.escalations && c.escalations.length > 0) {
        c.escalations.forEach((e) => {
          list.push({
            ...e,
            patient_display: e.patient_display || c.patient_name,
            insurer_name: e.insurer_name || c.insurer_name || c.insurer_id,
            urgency: c.urgency,
          });
        });
      }
    });
    return filter === 'OPEN' ? list.filter((e) => e.status !== 'RESOLVED') : list;
  }, [casesQuery.data, filter]);

  const selected = escalations.find((e) => e.id === selectedId) || escalations[0] || null;

  const handleAction = async (reason: string) => {
    if (!selected || !actionMode) return;
    setActionLoading(true);
    try {
      await hospitalApi.resolveEscalation(selected.case_id, selected.id, {
        action: actionMode,
        resolution: reason,
      });
      pushToast({ tone: 'success', title: `Escalation updated (${actionMode.replace(/_/g, ' ').toLowerCase()})` });
      setActionMode(null);
      casesQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Action failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setActionLoading(false);
    }
  };

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.escalations') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.escalations')}
          description="Exceptions that require a human decision, ordered by SLA countdown."
          actions={
            <div className="flex items-center gap-2">
              <SegmentedControl
                ariaLabel="Filter escalations"
                value={filter}
                onChange={setFilter}
                options={[
                  { value: 'OPEN', label: 'Open' },
                  { value: 'ALL', label: 'All' },
                ]}
              />
              <Button variant="secondary" size="sm" onClick={casesQuery.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
                {t('common.refresh')}
              </Button>
            </div>
          }
        />

        {casesQuery.status === 'loading' ? (
          <Skeleton className="h-64 w-full rounded-lg" />
        ) : casesQuery.status === 'error' && casesQuery.error ? (
          <ApiErrorPanel error={casesQuery.error} onRetry={casesQuery.refetch} />
        ) : escalations.length === 0 ? (
          <EmptyStatePanel
            title={t('empty.noCasesAttention')}
            description="Only defined exceptions (mismatch, grace period, high value, unreachable insurer, or missing consent) create escalations."
            icon={<CheckCircle2 className="h-5 w-5 text-success" />}
          />
        ) : (
          <div className="grid gap-6 lg:grid-cols-12">
            <div className="divide-y divide-line rounded-lg border border-line bg-surface lg:col-span-5">
              {escalations.map((esc) => {
                const sev = severityMeta(esc.severity);
                const active = selected?.id === esc.id;
                return (
                  <button
                    key={esc.id}
                    type="button"
                    onClick={() => setSelectedId(esc.id)}
                    className={`flex w-full flex-col items-start gap-1.5 px-4 py-3.5 text-left transition-colors hover:bg-subtle/60 ${active ? 'bg-primary-soft/60' : ''}`}
                  >
                    <div className="flex w-full items-center justify-between gap-2">
                      <StatusLabel tone={sev.tone} label={sev.label} />
                      <SlaCountdown dueIso={esc.sla_due_at} nowMs={now} />
                    </div>
                    <p className="text-sm font-semibold text-ink">{humanizeReasonCode(esc.reason_code)}</p>
                    <p className="text-xs text-muted">
                      {esc.patient_display} · {esc.insurer_name} · {esc.assignee_name || 'Unassigned'}
                    </p>
                  </button>
                );
              })}
            </div>

            <div className="rounded-lg border border-line bg-surface p-6 lg:col-span-7">
              {selected ? (
                <div className="space-y-5">
                  <div className="flex flex-wrap items-start justify-between gap-3 border-b border-line pb-4">
                    <div>
                      <div className="flex items-center gap-3">
                        <StatusLabel tone={severityMeta(selected.severity).tone} label={severityMeta(selected.severity).label} />
                        <SlaCountdown dueIso={selected.sla_due_at} nowMs={now} />
                      </div>
                      <h2 className="mt-2 text-lg font-semibold text-ink">{humanizeReasonCode(selected.reason_code)}</h2>
                      <p className="mt-1 text-sm text-muted">{selected.summary}</p>
                    </div>
                    <Link to={`/hospital/cases/${encodeURIComponent(selected.case_id)}`} className="text-sm font-medium text-primary hover:underline">
                      Open case
                    </Link>
                  </div>

                  {selected.what_agent_tried && selected.what_agent_tried.length > 0 && (
                    <div>
                      <h3 className="text-xs font-semibold text-muted">What the agent already tried</h3>
                      <ul className="mt-2 list-disc space-y-1 pl-5 text-sm text-ink">
                        {selected.what_agent_tried.map((step, i) => (
                          <li key={i}>{step}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {selected.recommended_next_step && (
                    <div className="border-t border-line pt-4">
                      <h3 className="text-xs font-semibold text-muted">Recommended next step</h3>
                      <p className="mt-1 text-sm text-ink">{selected.recommended_next_step}</p>
                    </div>
                  )}

                  <div className="flex flex-wrap items-center gap-2.5 border-t border-line pt-4">
                    <Button variant="primary" onClick={() => setActionMode('RESOLVE')}>Resolve</Button>
                    <Button variant="secondary" onClick={() => setActionMode('REASSIGN')}>Reassign</Button>
                    <Button variant="secondary" onClick={() => setActionMode('REQUEST_INFO')}>Request more info</Button>
                  </div>
                </div>
              ) : null}
            </div>
          </div>
        )}
      </div>

      <ConfirmReasonModal
        open={Boolean(actionMode)}
        onClose={() => setActionMode(null)}
        onConfirm={handleAction}
        title={
          actionMode === 'RESOLVE'
            ? 'Resolve escalation'
            : actionMode === 'REASSIGN'
              ? 'Reassign escalation'
              : 'Request more information'
        }
        description="Record a clear note for the case timeline and audit trail."
        confirmLabel="Submit"
        confirmVariant="primary"
        reasonLabel={actionMode === 'REASSIGN' ? 'Assignee ID and note' : 'Resolution / note'}
        loading={actionLoading}
      />
    </HospitalLayout>
  );
}
