import { RefreshCw, Search } from 'lucide-react';
import { useState } from 'react';
import { insurerApi } from '../../api/insurer';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  Input,
  PageIntro,
  TableSkeleton,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import { formatDateTimeIst } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

export function InsurerRequestsLog() {
  const { t } = usePreferences();
  const [hospitalId, setHospitalId] = useState('');
  const [patientRef, setPatientRef] = useState('');

  const query = useAsyncQuery(
    (signal) =>
      insurerApi.searchAuditMessages(
        { kind: 'incoming_request', hospital_id: hospitalId.trim() || undefined, patient_ref: patientRef.trim() || undefined },
        signal,
      ),
    [hospitalId, patientRef],
  );
  const rows = query.data ?? [];

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.requestsLog') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.requestsLog')}
          description="Incoming signed eligibility and pre-authorization requests received via A2A."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        <div className="flex flex-wrap items-center gap-3 rounded-lg border border-line bg-surface p-4">
          <div className="relative min-w-[200px] flex-1 sm:max-w-xs">
            <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted" aria-hidden="true" />
            <Input value={hospitalId} onChange={(e) => setHospitalId(e.target.value)} placeholder="Filter by hospital ID…" className="pl-9" />
          </div>
          <Input value={patientRef} onChange={(e) => setPatientRef(e.target.value)} placeholder="Patient / case reference…" className="w-56 font-mono text-xs" />
        </div>

        {query.status === 'loading' ? (
          <TableSkeleton rows={6} cols={5} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : rows.length === 0 ? (
          <EmptyStatePanel title="No incoming requests logged" description="A2A messages appear here once partner hospitals send requests." />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[720px] border-collapse text-left text-sm">
              <thead className="bg-canvas/70 text-xs font-medium text-muted">
                <tr className="border-b border-line">
                  <th className="px-4 py-2.5">Message / Action</th>
                  <th className="px-4 py-2.5">Hospital</th>
                  <th className="px-4 py-2.5">Reference</th>
                  <th className="px-4 py-2.5">Summary</th>
                  <th className="px-4 py-2.5 text-right">Received</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {rows.map((r) => (
                  <tr key={r.id} className="hover:bg-subtle/50">
                    <td className="px-4 py-3 font-mono text-xs font-semibold text-ink">{r.action}</td>
                    <td className="px-4 py-3 text-xs text-ink">{r.hospital_name || r.actor_id}</td>
                    <td className="px-4 py-3 font-mono text-xs text-muted">{r.patient_ref || r.entity_id || '—'}</td>
                    <td className="px-4 py-3 text-xs text-muted">{r.description || '—'}</td>
                    <td className="px-4 py-3 text-right font-mono text-xs tabular-nums text-muted">{formatDateTimeIst(r.occurred_at)}</td>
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
