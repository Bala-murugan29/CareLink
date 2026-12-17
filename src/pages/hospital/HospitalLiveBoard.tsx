import { RefreshCw, Search, Send, Trash2, Wifi, WifiOff } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { ApiError, subscribeCaseUpdates, type WsConnectionState } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { eligibilityMeta, urgencyMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  Input,
  MetricStrip,
  PageIntro,
  SegmentedControl,
  Skeleton,
  StatusLabel,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useNow, useOfflineCaseQueue, useOnlineStatus } from '../../hooks/useAsyncQuery';
import type { Urgency, VerificationCase } from '../../types/domain';
import { formatElapsed, formatTimeIst, getInitials, maskPolicyNumber } from '../../utils/format';
import { HospitalLayout } from './HospitalLayout';

type BoardColumnKey = 'verifying' | 'attention' | 'approved' | 'closed';

function classifyCase(c: VerificationCase): BoardColumnKey {
  if (c.state === 'CLOSED' || c.state === 'EXPIRED') return 'closed';
  if (
    c.state === 'ESCALATED' ||
    c.state === 'FAILED' ||
    c.insurer_unreachable ||
    c.eligibility?.status === 'IDENTITY_MISMATCH' ||
    c.eligibility?.status === 'NEEDS_REVIEW' ||
    c.eligibility?.status === 'GRACE_PERIOD' ||
    c.eligibility?.status === 'LAPSED' ||
    c.eligibility?.status === 'INACTIVE' ||
    c.eligibility?.status === 'NOT_FOUND'
  ) {
    return 'attention';
  }
  if (
    c.state === 'RESOLVED' ||
    c.state === 'PREAUTH_DECIDED' ||
    c.outcome === 'ELIGIBLE' ||
    c.outcome === 'EMERGENCY_OVERRIDE' ||
    c.eligibility?.status === 'ACTIVE'
  ) {
    return 'approved';
  }
  return 'verifying';
}

const COLUMNS: Array<{ key: BoardColumnKey; title: string; emptyText: string }> = [
  { key: 'verifying', title: 'Verifying', emptyText: 'No active checks in flight.' },
  { key: 'attention', title: 'Needs attention', emptyText: 'No cases need attention. Agents are handling everything.' },
  { key: 'approved', title: 'Approved', emptyText: 'No approved verifications today.' },
  { key: 'closed', title: 'Closed (today)', emptyText: 'No closed cases today.' },
];

export function HospitalLiveBoard() {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const navigate = useNavigate();
  const online = useOnlineStatus();
  const now = useNow(1000, true);
  const { queue, remove, updateError } = useOfflineCaseQueue();

  const [urgencyFilter, setUrgencyFilter] = useState<'ALL' | Urgency>('ALL');
  const [search, setSearch] = useState('');
  const [wsState, setWsState] = useState<WsConnectionState>('disconnected');
  const [sendingKey, setSendingKey] = useState<string | null>(null);

  const casesQuery = useAsyncQuery(
    (signal) =>
      hospitalApi.listCases({
        urgency: urgencyFilter === 'ALL' ? undefined : urgencyFilter,
        q: search.trim() || undefined,
        signal,
      }),
    [urgencyFilter, search],
  );

  const summaryQuery = useAsyncQuery((signal) => hospitalApi.getDashboardSummary({}, signal), []);
  const insurersQuery = useAsyncQuery((signal) => hospitalApi.listInsurers(signal), []);

  useEffect(() => {
    const unsub = subscribeCaseUpdates({
      onStateChange: setWsState,
      onEvent: () => {
        casesQuery.refetch();
        summaryQuery.refetch();
      },
    });
    return unsub;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const grouped = useMemo(() => {
    const map: Record<BoardColumnKey, VerificationCase[]> = {
      verifying: [],
      attention: [],
      approved: [],
      closed: [],
    };
    (casesQuery.data ?? []).forEach((c) => {
      map[classifyCase(c)].push(c);
    });
    return map;
  }, [casesQuery.data]);

  const insurersOnline = insurersQuery.data?.filter((i) => i.health_status === 'UP').length;
  const insurersTotal = insurersQuery.data?.length;
  const summary = summaryQuery.data;

  const metricItems = [
    {
      label: 'Insurer agents online',
      value:
        insurersTotal !== undefined
          ? `${insurersOnline ?? 0}/${insurersTotal}`
          : summary?.insurers_total !== undefined
            ? `${summary.insurers_online ?? 0}/${summary.insurers_total}`
            : '—',
      hint: wsState === 'connected' ? 'Live stream connected' : 'Live stream not connected',
    },
    {
      label: 'Avg verification time',
      value:
        summary?.avg_verification_seconds !== undefined && summary.avg_verification_seconds !== null
          ? `${summary.avg_verification_seconds}s`
          : '—',
      hint: 'Target: under 30s',
    },
    {
      label: 'Auto-resolve rate',
      value:
        summary?.auto_resolve_rate_percent !== undefined && summary.auto_resolve_rate_percent !== null
          ? `${summary.auto_resolve_rate_percent}%`
          : '—',
      hint: 'No human touch',
    },
    {
      label: 'Needs attention',
      value: casesQuery.status === 'success' ? String(grouped.attention.length) : '—',
      hint: 'Only column requiring action',
      tone: grouped.attention.length > 0 ? ('warning' as const) : ('neutral' as const),
    },
  ];

  const handleRetryQueued = async (idempotencyKey: string) => {
    const item = queue.find((q) => q.idempotency_key === idempotencyKey);
    if (!item) return;
    setSendingKey(idempotencyKey);
    try {
      const res = await hospitalApi.createCase(item.payload, item.idempotency_key);
      remove(idempotencyKey);
      pushToast({ tone: 'success', title: 'Queued verification submitted', detail: `Case ${res.case_id.slice(0, 8)} created.` });
      navigate(`/hospital/cases/${encodeURIComponent(res.case_id)}`);
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : 'Unable to send queued case.';
      updateError(idempotencyKey, msg);
      pushToast({ tone: 'danger', title: 'Still unable to submit', detail: msg });
    } finally {
      setSendingKey(null);
    }
  };

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.liveBoard') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.liveBoard')}
          description="Agents handle routine checks automatically. Only items in Needs attention require staff action."
          actions={
            <div className="flex items-center gap-3">
              <span className="inline-flex items-center gap-1.5 text-xs font-medium text-muted">
                {wsState === 'connected' ? (
                  <Wifi className="h-3.5 w-3.5 text-success" aria-hidden="true" />
                ) : (
                  <WifiOff className="h-3.5 w-3.5 text-muted" aria-hidden="true" />
                )}
                <span>
                  {wsState === 'connected'
                    ? 'Live'
                    : wsState === 'connecting' || wsState === 'reconnecting'
                      ? 'Reconnecting'
                      : 'Stream offline'}
                </span>
              </span>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => {
                  casesQuery.refetch();
                  summaryQuery.refetch();
                  insurersQuery.refetch();
                }}
                loading={casesQuery.isRefetching}
                icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}
              >
                {t('common.refresh')}
              </Button>
            </div>
          }
        />

        <MetricStrip items={metricItems} />

        {queue.length > 0 && (
          <section className="rounded-lg border border-warning-line bg-warning-soft/70 p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-semibold text-warning">
                Queued verifications saved locally ({queue.length})
              </h2>
              <span className="text-xs text-muted">Each retains its original Idempotency-Key for safe retry.</span>
            </div>
            <div className="mt-3 divide-y divide-warning-line/60">
              {queue.map((item) => (
                <div key={item.idempotency_key} className="flex flex-wrap items-center justify-between gap-3 py-2.5 text-sm">
                  <div className="min-w-0">
                    <p className="font-medium text-ink">
                      {item.payload.patient.full_name} ·{' '}
                      <span className="font-mono text-xs">{maskPolicyNumber(item.payload.insurance.policy_number)}</span>
                    </p>
                    <p className="text-xs text-muted">
                      Saved at {formatTimeIst(item.queued_at)}
                      {item.last_error ? ` · ${item.last_error}` : ''}
                    </p>
                  </div>
                  <div className="flex items-center gap-2">
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={!online}
                      loading={sendingKey === item.idempotency_key}
                      onClick={() => void handleRetryQueued(item.idempotency_key)}
                      icon={<Send className="h-3.5 w-3.5" aria-hidden="true" />}
                    >
                      Send now
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => remove(item.idempotency_key)}
                      icon={<Trash2 className="h-3.5 w-3.5" aria-hidden="true" />}
                    >
                      Discard
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          </section>
        )}

        {/* Filter bar */}
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <SegmentedControl
            ariaLabel="Filter by urgency"
            value={urgencyFilter}
            onChange={setUrgencyFilter}
            options={[
              { value: 'ALL', label: 'All urgencies' },
              { value: 'EMERGENCY', label: 'Emergency' },
              { value: 'URGENT', label: 'Urgent' },
              { value: 'PLANNED', label: 'Planned' },
            ]}
          />
          <div className="relative w-full sm:max-w-xs">
            <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted" aria-hidden="true" />
            <Input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search patient or policy…"
              className="pl-9"
              aria-label="Search cases"
            />
          </div>
        </div>

        {/* Kanban board */}
        {casesQuery.status === 'error' && casesQuery.error ? (
          <ApiErrorPanel
            error={casesQuery.error}
            onRetry={casesQuery.refetch}
            title="Unable to load live verification board"
          />
        ) : (
          <div className="grid grid-cols-1 gap-5 md:grid-cols-2 xl:grid-cols-4">
            {COLUMNS.map((col) => {
              const items = grouped[col.key];
              return (
                <section key={col.key} aria-label={col.title} className="flex min-w-0 flex-col gap-2.5">
                  <div className="flex items-center justify-between px-0.5">
                    <h2 className="text-sm font-semibold text-ink">{col.title}</h2>
                    <span className="font-mono text-xs tabular-nums text-muted">
                      {casesQuery.status === 'loading' ? '—' : items.length}
                    </span>
                  </div>
                  <div className="min-h-[220px] divide-y divide-line rounded-lg border border-line bg-surface">
                    {casesQuery.status === 'loading' ? (
                      <div className="space-y-3 p-4">
                        <Skeleton className="h-4 w-2/3" />
                        <Skeleton className="h-3.5 w-1/2" />
                        <Skeleton className="h-3.5 w-3/4" />
                      </div>
                    ) : items.length === 0 ? (
                      <p className="p-4 text-xs leading-relaxed text-muted">{col.emptyText}</p>
                    ) : (
                      items.map((c) => {
                        const urg = urgencyMeta(c.urgency);
                        const elig = eligibilityMeta(c.eligibility?.status);
                        return (
                          <Link
                            key={c.case_id}
                            to={`/hospital/cases/${encodeURIComponent(c.case_id)}`}
                            className="block space-y-2 p-4 transition-colors hover:bg-subtle/60 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-primary"
                          >
                            <div className="flex items-baseline justify-between gap-2">
                              <span className="truncate text-sm font-semibold text-ink">
                                {c.patient_initials || getInitials(c.patient_name)} · {c.insurer_name || c.insurer_id}
                              </span>
                              <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted">
                                {formatElapsed(c.created_at, now)}
                              </span>
                            </div>
                            <p className="font-mono text-xs text-muted">{maskPolicyNumber(c.policy_number)}</p>
                            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                              <StatusLabel tone={urg.tone} label={urg.label} />
                              <span aria-hidden="true" className="text-muted">·</span>
                              <StatusLabel tone={elig.tone} label={elig.label} />
                            </div>
                          </Link>
                        );
                      })
                    )}
                  </div>
                </section>
              );
            })}
          </div>
        )}
      </div>
    </HospitalLayout>
  );
}
