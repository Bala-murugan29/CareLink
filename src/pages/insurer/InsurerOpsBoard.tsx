import { ArrowRight, RefreshCw } from 'lucide-react';
import { Link } from 'react-router-dom';
import { insurerApi } from '../../api/insurer';
import { SlaCountdown } from '../../components/domain/SlaCountdown';
import { partnerHealthMeta, severityMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  MetricStrip,
  PageIntro,
  Skeleton,
  StatusLabel,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useAsyncQuery, useNow } from '../../hooks/useAsyncQuery';
import { formatInrMinor } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

export function InsurerOpsBoard() {
  const { t } = usePreferences();
  const now = useNow(1000, true);

  const metricsQuery = useAsyncQuery((signal) => insurerApi.getMetricsSummary({}, signal), []);
  const reviewsQuery = useAsyncQuery((signal) => insurerApi.listReviews({ status: 'OPEN' }, signal), []);

  const m = metricsQuery.data;
  const reviews = reviewsQuery.data ?? [];
  const heatmap = m?.hospital_heatmap ?? [];

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.opsBoard') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.opsBoard')}
          description="Live insurer agent throughput, priority review queue, and hospital network status."
          actions={
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                metricsQuery.refetch();
                reviewsQuery.refetch();
              }}
              loading={metricsQuery.isRefetching || reviewsQuery.isRefetching}
              icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}
            >
              {t('common.refresh')}
            </Button>
          }
        />

        <MetricStrip
          items={[
            { label: 'Requests / min', value: m?.requests_per_minute != null ? String(m.requests_per_minute) : '—' },
            {
              label: 'Auto-decision rate',
              value: m?.auto_decision_rate_percent != null ? `${m.auto_decision_rate_percent}%` : '—',
              tone: 'success',
            },
            { label: 'Avg processing time', value: m?.avg_processing_ms != null ? `${m.avg_processing_ms} ms` : '—' },
            {
              label: 'Needs review',
              value: m?.needs_review_count != null ? String(m.needs_review_count) : reviewsQuery.status === 'success' ? String(reviews.length) : '—',
              tone: (m?.needs_review_count || reviews.length) > 0 ? 'warning' : 'neutral',
            },
          ]}
        />

        <div className="grid gap-6 lg:grid-cols-12">
          {/* NEEDS_REVIEW queue */}
          <section className="space-y-3 lg:col-span-7">
            <div className="flex items-center justify-between">
              <h2 className="text-sm font-semibold text-ink">Needs review queue</h2>
              <Link to="/insurer/reviews" className="inline-flex items-center gap-1 text-xs font-medium text-primary hover:underline">
                View all <ArrowRight className="h-3 w-3" aria-hidden="true" />
              </Link>
            </div>

            {reviewsQuery.status === 'loading' ? (
              <Skeleton className="h-56 rounded-lg" />
            ) : reviewsQuery.status === 'error' && reviewsQuery.error ? (
              <ApiErrorPanel compact error={reviewsQuery.error} onRetry={reviewsQuery.refetch} />
            ) : reviews.length === 0 ? (
              <EmptyStatePanel
                compact
                title="No cases awaiting review"
                description="All incoming requests passed automated rule thresholds or have already been decided."
              />
            ) : (
              <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                {reviews.slice(0, 8).map((r) => (
                  <Link
                    key={r.review_id}
                    to={`/insurer/reviews/${encodeURIComponent(r.review_id)}`}
                    className="flex flex-col gap-1.5 px-4 py-3.5 transition-colors hover:bg-subtle/50 sm:flex-row sm:items-center sm:justify-between"
                  >
                    <div className="min-w-0 space-y-0.5">
                      <div className="flex items-center gap-2.5">
                        <StatusLabel tone={severityMeta(r.priority).tone} label={severityMeta(r.priority).label} />
                        <span className="truncate text-sm font-semibold text-ink">{r.hospital_name}</span>
                      </div>
                      <p className="truncate text-xs text-muted">
                        {r.patient_display} · {r.procedure_summary || 'Pre-auth review'} ·{' '}
                        <span className="font-mono tabular-nums text-ink">{formatInrMinor(r.estimated_amount_minor)}</span>
                      </p>
                    </div>
                    <SlaCountdown dueIso={r.sla_due_at} nowMs={now} />
                  </Link>
                ))}
              </div>
            )}
          </section>

          {/* Hospital status heatmap */}
          <section className="space-y-3 lg:col-span-5">
            <div className="flex items-center justify-between">
              <h2 className="text-sm font-semibold text-ink">Hospital status heatmap</h2>
              <Link to="/insurer/hospitals" className="text-xs font-medium text-primary hover:underline">
                Manage network
              </Link>
            </div>

            {metricsQuery.status === 'loading' ? (
              <Skeleton className="h-56 rounded-lg" />
            ) : metricsQuery.status === 'error' && metricsQuery.error ? (
              <ApiErrorPanel compact error={metricsQuery.error} onRetry={metricsQuery.refetch} />
            ) : heatmap.length === 0 ? (
              <EmptyStatePanel
                compact
                title="No hospital activity reported yet"
                description="Live per-hospital status tiles appear once GET /metrics/summary returns hospital_heatmap entries."
              />
            ) : (
              <div className="grid grid-cols-2 gap-3">
                {heatmap.map((h) => {
                  const hm = partnerHealthMeta(h.status);
                  const bg =
                    h.status === 'UP'
                      ? 'bg-success-soft/50 border-success-line'
                      : h.status === 'DEGRADED'
                        ? 'bg-warning-soft/60 border-warning-line'
                        : 'bg-danger-soft/60 border-danger-line';
                  return (
                    <div key={h.hospital_id} className={`rounded-lg border p-3.5 ${bg}`}>
                      <p className="truncate text-xs font-semibold text-ink">{h.name}</p>
                      <div className="mt-2 flex items-center justify-between gap-2">
                        <StatusLabel tone={hm.tone} label={hm.label} />
                        <span className="font-mono text-xs tabular-nums text-muted">{h.volume_1h}/hr</span>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </div>
      </div>
    </InsurerLayout>
  );
}
