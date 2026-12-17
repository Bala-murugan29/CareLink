import { ArrowRight, RefreshCw, Search } from 'lucide-react';
import { useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { insurerApi } from '../../api/insurer';
import { SlaCountdown } from '../../components/domain/SlaCountdown';
import { reviewStatusMeta, severityMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  Input,
  PageIntro,
  SegmentedControl,
  Select,
  StatusLabel,
  TableSkeleton,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useAsyncQuery, useNow } from '../../hooks/useAsyncQuery';
import { formatInrMinor } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

export function InsurerReviewQueue() {
  const { t } = usePreferences();
  const navigate = useNavigate();
  const now = useNow(1000, true);

  const [status, setStatus] = useState('OPEN');
  const [priority, setPriority] = useState('');
  const [search, setSearch] = useState('');
  const [directId, setDirectId] = useState('');

  const query = useAsyncQuery(
    (signal) =>
      insurerApi.listReviews(
        { status: status === 'ALL' ? undefined : status, priority: priority || undefined, q: search.trim() || undefined },
        signal,
      ),
    [status, priority, search],
  );

  const rows = query.data ?? [];

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.reviewQueue') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.reviewQueue')}
          description="Priority-sorted cases flagged for claims officer judgment."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} loading={query.isRefetching} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        <div className="flex flex-col gap-3 rounded-lg border border-line bg-surface p-4 lg:flex-row lg:items-center lg:justify-between">
          <div className="flex flex-1 flex-wrap items-center gap-3">
            <div className="relative min-w-[200px] flex-1 sm:max-w-xs">
              <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted" aria-hidden="true" />
              <Input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search hospital or review…" className="pl-9" />
            </div>
            <SegmentedControl
              ariaLabel="Review status"
              value={status}
              onChange={setStatus}
              options={[
                { value: 'OPEN', label: 'Open' },
                { value: 'IN_PROGRESS', label: 'In review' },
                { value: 'DONE', label: 'Decided' },
                { value: 'ALL', label: 'All' },
              ]}
            />
            <Select aria-label="Priority" value={priority} onChange={(e) => setPriority(e.target.value)} className="w-auto min-w-[140px]">
              <option value="">All priorities</option>
              <option value="CRITICAL">Critical</option>
              <option value="HIGH">High</option>
              <option value="MEDIUM">Medium</option>
              <option value="LOW">Low</option>
            </Select>
          </div>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (directId.trim()) navigate(`/insurer/reviews/${encodeURIComponent(directId.trim())}`);
            }}
            className="flex items-center gap-2 border-t border-line pt-3 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-3"
          >
            <Input value={directId} onChange={(e) => setDirectId(e.target.value)} placeholder="Open review ID…" className="w-40 font-mono text-xs" />
            <Button variant="secondary" size="sm" type="submit" icon={<ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />}>
              Open
            </Button>
          </form>
        </div>

        {query.status === 'loading' ? (
          <TableSkeleton rows={6} cols={6} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : rows.length === 0 ? (
          <EmptyStatePanel title="No review tasks match the current filters" description="Flagged pre-authorization and eligibility cases appear here in priority order." />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[820px] border-collapse text-left text-sm">
              <thead className="bg-canvas/70 text-xs font-medium text-muted">
                <tr className="border-b border-line">
                  <th className="px-4 py-2.5">Review & hospital</th>
                  <th className="px-4 py-2.5">Patient</th>
                  <th className="px-4 py-2.5">Priority</th>
                  <th className="px-4 py-2.5">Status</th>
                  <th className="px-4 py-2.5 text-right">Estimate</th>
                  <th className="px-4 py-2.5 text-right">Risk</th>
                  <th className="px-4 py-2.5 text-right">SLA</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {rows.map((r) => (
                  <tr key={r.review_id} className="hover:bg-subtle/50">
                    <td className="px-4 py-3">
                      <Link to={`/insurer/reviews/${encodeURIComponent(r.review_id)}`} className="font-medium text-ink hover:text-primary">
                        {r.hospital_name}
                      </Link>
                      <div className="font-mono text-xs text-muted">#{r.review_id.slice(0, 10)} · {r.reason || 'NEEDS_REVIEW'}</div>
                    </td>
                    <td className="px-4 py-3 text-xs text-ink">{r.patient_display}</td>
                    <td className="px-4 py-3"><StatusLabel tone={severityMeta(r.priority).tone} label={severityMeta(r.priority).label} /></td>
                    <td className="px-4 py-3"><StatusLabel tone={reviewStatusMeta(r.status).tone} label={reviewStatusMeta(r.status).label} /></td>
                    <td className="px-4 py-3 text-right font-mono text-xs tabular-nums text-ink">{formatInrMinor(r.estimated_amount_minor)}</td>
                    <td className="px-4 py-3 text-right font-mono text-xs tabular-nums text-muted">
                      {r.risk_score !== undefined ? r.risk_score.toFixed(2) : '—'}
                    </td>
                    <td className="px-4 py-3 text-right"><SlaCountdown dueIso={r.sla_due_at} nowMs={now} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </InsurerLayout>
  );
}
