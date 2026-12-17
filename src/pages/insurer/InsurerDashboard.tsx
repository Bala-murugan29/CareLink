import { RefreshCw } from 'lucide-react';
import { Bar, BarChart, CartesianGrid, Legend, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { insurerApi } from '../../api/insurer';
import { ApiErrorPanel, Button, MetricStrip, PageIntro, Skeleton } from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import { InsurerLayout } from './InsurerLayout';

export function InsurerDashboard() {
  const { t, theme } = usePreferences();
  const query = useAsyncQuery((signal) => insurerApi.getMetricsSummary({}, signal), []);
  const m = query.data;

  const gridColor = theme === 'dark' ? '#2B3440' : '#E5E9EF';
  const axisColor = theme === 'dark' ? '#9AA4B2' : '#4B5563';
  const successStroke = theme === 'dark' ? '#3FB950' : '#1A7F4B';
  const warningStroke = theme === 'dark' ? '#E3B341' : '#D98E04';
  const primaryStroke = theme === 'dark' ? '#58A6FF' : '#1F6FEB';

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.dashboard') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.dashboard')}
          description="Operational KPIs, automated vs. manual decisions, and SLA health."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        {query.status === 'loading' ? (
          <Skeleton className="h-72 rounded-lg" />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : (
          <>
            <MetricStrip
              items={[
                { label: 'Active hospitals', value: m?.total_hospitals != null ? `${m.active_hospitals ?? 0}/${m.total_hospitals}` : '—' },
                { label: 'Auto-decision rate', value: m?.auto_decision_rate_percent != null ? `${m.auto_decision_rate_percent}%` : '—', tone: 'success' },
                { label: 'SLA at risk', value: m?.sla_at_risk_count != null ? String(m.sla_at_risk_count) : '—', tone: m?.sla_at_risk_count ? 'danger' : 'neutral' },
                { label: 'Open risk flags', value: m?.open_flags_count != null ? String(m.open_flags_count) : '—', tone: m?.open_flags_count ? 'warning' : 'neutral' },
              ]}
            />

            <div className="grid gap-5 lg:grid-cols-2">
              <section className="rounded-lg border border-line bg-surface p-5">
                <h2 className="text-sm font-semibold text-ink">Automated vs. manual review</h2>
                <div className="mt-4 h-[240px] w-full min-w-0">
                  {!m?.throughput_series?.length ? (
                    <div className="flex h-full items-center justify-center rounded border border-dashed border-line text-xs text-muted">
                      No throughput series returned yet.
                    </div>
                  ) : (
                    <ResponsiveContainer width="100%" height={240}>
                      <BarChart data={m.throughput_series} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                        <CartesianGrid strokeDasharray="3 3" stroke={gridColor} vertical={false} />
                        <XAxis dataKey="label" tick={{ fill: axisColor, fontSize: 11 }} />
                        <YAxis tick={{ fill: axisColor, fontSize: 11 }} />
                        <Tooltip />
                        <Legend wrapperStyle={{ fontSize: 11 }} />
                        <Bar dataKey="auto" name="Auto-decided" fill={successStroke} radius={[3, 3, 0, 0]} />
                        <Bar dataKey="review" name="Needs review" fill={warningStroke} radius={[3, 3, 0, 0]} />
                      </BarChart>
                    </ResponsiveContainer>
                  )}
                </div>
              </section>

              <section className="rounded-lg border border-line bg-surface p-5">
                <h2 className="text-sm font-semibold text-ink">Decision breakdown</h2>
                <div className="mt-4 h-[240px] w-full min-w-0">
                  {!m?.decision_breakdown?.length ? (
                    <div className="flex h-full items-center justify-center rounded border border-dashed border-line text-xs text-muted">
                      No decision breakdown returned yet.
                    </div>
                  ) : (
                    <ResponsiveContainer width="100%" height={240}>
                      <BarChart data={m.decision_breakdown} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                        <CartesianGrid strokeDasharray="3 3" stroke={gridColor} vertical={false} />
                        <XAxis dataKey="decision" tick={{ fill: axisColor, fontSize: 11 }} />
                        <YAxis tick={{ fill: axisColor, fontSize: 11 }} />
                        <Tooltip />
                        <Bar dataKey="count" fill={primaryStroke} radius={[3, 3, 0, 0]} />
                      </BarChart>
                    </ResponsiveContainer>
                  )}
                </div>
              </section>
            </div>
          </>
        )}
      </div>
    </InsurerLayout>
  );
}
