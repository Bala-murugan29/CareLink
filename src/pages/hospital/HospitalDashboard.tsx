import { RefreshCw } from 'lucide-react';
import { useState } from 'react';
import {
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { hospitalApi } from '../../api/hospital';
import {
  ApiErrorPanel,
  Button,
  Input,
  MetricStrip,
  PageIntro,
  Select,
  Skeleton,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import { HospitalLayout } from './HospitalLayout';

function ChartFrame({ title, subtitle, isEmpty, children }: { title: string; subtitle: string; isEmpty: boolean; children: React.ReactNode }) {
  return (
    <section className="rounded-lg border border-line bg-surface p-5">
      <h2 className="text-sm font-semibold text-ink">{title}</h2>
      <p className="mt-0.5 text-xs text-muted">{subtitle}</p>
      <div className="mt-4 h-[230px] w-full min-w-0">
        {isEmpty ? (
          <div className="flex h-full items-center justify-center rounded border border-dashed border-line text-xs text-muted">
            No series data returned yet.
          </div>
        ) : (
          children
        )}
      </div>
    </section>
  );
}

export function HospitalDashboard() {
  const { t, theme } = usePreferences();
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [insurerId, setInsurerId] = useState('');
  const [urgency, setUrgency] = useState('');

  const insurersQuery = useAsyncQuery((signal) => hospitalApi.listInsurers(signal), []);
  const query = useAsyncQuery(
    (signal) =>
      hospitalApi.getDashboardSummary(
        { from: from || undefined, to: to || undefined, insurer_id: insurerId || undefined, urgency: urgency || undefined },
        signal,
      ),
    [from, to, insurerId, urgency],
  );

  const d = query.data;
  const gridColor = theme === 'dark' ? '#2B3440' : '#E5E9EF';
  const axisColor = theme === 'dark' ? '#9AA4B2' : '#4B5563';
  const primaryStroke = theme === 'dark' ? '#58A6FF' : '#1F6FEB';
  const successStroke = theme === 'dark' ? '#3FB950' : '#1A7F4B';
  const warningStroke = theme === 'dark' ? '#E3B341' : '#D98E04';
  const dangerStroke = theme === 'dark' ? '#F85149' : '#B92E2E';

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.dashboard') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.dashboard')}
          description="Verification latency, automation rate, escalations, and rejection trends."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} loading={query.isRefetching} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        <div className="flex flex-wrap items-center gap-3 rounded-lg border border-line bg-surface p-4">
          <Input type="date" aria-label="From date" value={from} onChange={(e) => setFrom(e.target.value)} className="w-auto" />
          <span className="text-xs text-muted">to</span>
          <Input type="date" aria-label="To date" value={to} onChange={(e) => setTo(e.target.value)} className="w-auto" />
          <Select aria-label="Insurer" value={insurerId} onChange={(e) => setInsurerId(e.target.value)} className="w-auto min-w-[160px]">
            <option value="">All insurers</option>
            {(insurersQuery.data ?? []).map((i) => (
              <option key={i.id} value={i.id}>{i.name}</option>
            ))}
          </Select>
          <Select aria-label="Urgency" value={urgency} onChange={(e) => setUrgency(e.target.value)} className="w-auto min-w-[140px]">
            <option value="">All urgencies</option>
            <option value="EMERGENCY">Emergency</option>
            <option value="URGENT">Urgent</option>
            <option value="PLANNED">Planned</option>
          </Select>
        </div>

        {query.status === 'loading' ? (
          <div className="space-y-4">
            <Skeleton className="h-24 w-full rounded-lg" />
            <div className="grid gap-5 lg:grid-cols-2">
              <Skeleton className="h-72 rounded-lg" />
              <Skeleton className="h-72 rounded-lg" />
            </div>
          </div>
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : (
          <>
            <MetricStrip
              items={[
                { label: 'Median verification time', value: d?.median_verification_seconds != null ? `${d.median_verification_seconds}s` : '—' },
                { label: 'Auto-resolved', value: d?.auto_resolve_rate_percent != null ? `${d.auto_resolve_rate_percent}%` : '—', tone: 'success' },
                { label: 'Cases today', value: d?.total_cases_today != null ? String(d.total_cases_today) : '—' },
                { label: 'Open escalations', value: d?.open_escalations_count != null ? String(d.open_escalations_count) : '—', tone: d?.open_escalations_count ? 'warning' : 'neutral' },
              ]}
            />

            <div className="grid gap-5 lg:grid-cols-2">
              <ChartFrame title="Escalations by reason" subtitle="Count of exceptions requiring human intervention" isEmpty={!d?.escalations_by_reason?.length}>
                <ResponsiveContainer width="100%" height={230}>
                  <BarChart data={d?.escalations_by_reason || []} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke={gridColor} vertical={false} />
                    <XAxis dataKey="reason" tick={{ fill: axisColor, fontSize: 11 }} />
                    <YAxis tick={{ fill: axisColor, fontSize: 11 }} />
                    <Tooltip />
                    <Bar dataKey="count" fill={warningStroke} radius={[3, 3, 0, 0]} />
                  </BarChart>
                </ResponsiveContainer>
              </ChartFrame>

              <ChartFrame title="Insurer response times" subtitle="Median seconds per partner agent" isEmpty={!d?.insurer_response_times?.length}>
                <ResponsiveContainer width="100%" height={230}>
                  <BarChart data={d?.insurer_response_times || []} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke={gridColor} vertical={false} />
                    <XAxis dataKey="insurer" tick={{ fill: axisColor, fontSize: 11 }} />
                    <YAxis tick={{ fill: axisColor, fontSize: 11 }} />
                    <Tooltip />
                    <Bar dataKey="median_seconds" name="Median (s)" fill={primaryStroke} radius={[3, 3, 0, 0]} />
                  </BarChart>
                </ResponsiveContainer>
              </ChartFrame>

              <ChartFrame title="Night vs. day volume" subtitle="Verification volume across shift windows" isEmpty={!d?.volume_by_shift?.length}>
                <ResponsiveContainer width="100%" height={230}>
                  <BarChart data={d?.volume_by_shift || []} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke={gridColor} vertical={false} />
                    <XAxis dataKey="label" tick={{ fill: axisColor, fontSize: 11 }} />
                    <YAxis tick={{ fill: axisColor, fontSize: 11 }} />
                    <Tooltip />
                    <Legend wrapperStyle={{ fontSize: 11 }} />
                    <Bar dataKey="day" name="Day shift" fill={primaryStroke} radius={[3, 3, 0, 0]} />
                    <Bar dataKey="night" name="Night shift" fill={successStroke} radius={[3, 3, 0, 0]} />
                  </BarChart>
                </ResponsiveContainer>
              </ChartFrame>

              <ChartFrame title="Claim-rejection trends" subtitle="Eligibility-related rejection rate (%)" isEmpty={!d?.rejection_trends?.length}>
                <ResponsiveContainer width="100%" height={230}>
                  <LineChart data={d?.rejection_trends || []} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" stroke={gridColor} vertical={false} />
                    <XAxis dataKey="date" tick={{ fill: axisColor, fontSize: 11 }} />
                    <YAxis tick={{ fill: axisColor, fontSize: 11 }} />
                    <Tooltip />
                    <Line type="monotone" dataKey="rate_percent" name="Rejection %" stroke={dangerStroke} strokeWidth={2} dot={{ r: 3 }} />
                  </LineChart>
                </ResponsiveContainer>
              </ChartFrame>
            </div>
          </>
        )}
      </div>
    </HospitalLayout>
  );
}
