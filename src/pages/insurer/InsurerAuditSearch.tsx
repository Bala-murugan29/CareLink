import { ChevronDown, ChevronUp, RefreshCw } from 'lucide-react';
import { Fragment, useState } from 'react';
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

export function InsurerAuditSearch() {
  const { t } = usePreferences();
  const [hospitalId, setHospitalId] = useState('');
  const [patientRef, setPatientRef] = useState('');
  const [action, setAction] = useState('');
  const [officer, setOfficer] = useState('');
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [openId, setOpenId] = useState<string | null>(null);

  const query = useAsyncQuery(
    (signal) =>
      insurerApi.searchAuditMessages(
        {
          hospital_id: hospitalId.trim() || undefined,
          patient_ref: patientRef.trim() || undefined,
          action: action.trim() || undefined,
          officer: officer.trim() || undefined,
          from: from || undefined,
          to: to || undefined,
        },
        signal,
      ),
    [hospitalId, patientRef, action, officer, from, to],
  );
  const rows = query.data ?? [];

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.auditSearch') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.auditSearch')}
          description="Search append-only, hash-chained A2A messages and officer actions."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        <div className="grid gap-3 rounded-lg border border-line bg-surface p-4 sm:grid-cols-2 lg:grid-cols-6">
          <Input value={hospitalId} onChange={(e) => setHospitalId(e.target.value)} placeholder="Hospital ID" />
          <Input value={patientRef} onChange={(e) => setPatientRef(e.target.value)} placeholder="Patient reference" className="font-mono text-xs" />
          <Input value={action} onChange={(e) => setAction(e.target.value)} placeholder="Action" className="font-mono text-xs" />
          <Input value={officer} onChange={(e) => setOfficer(e.target.value)} placeholder="Officer" />
          <Input type="date" aria-label="From date" value={from} onChange={(e) => setFrom(e.target.value)} />
          <Input type="date" aria-label="To date" value={to} onChange={(e) => setTo(e.target.value)} />
        </div>

        {query.status === 'loading' ? (
          <TableSkeleton rows={6} cols={5} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : rows.length === 0 ? (
          <EmptyStatePanel title="No matching audit entries" description="Adjust filters or verify GET /audit/messages is connected." />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[760px] border-collapse text-left text-sm">
              <thead className="bg-canvas/70 text-xs font-medium text-muted">
                <tr className="border-b border-line">
                  <th className="w-10 px-4 py-2.5" />
                  <th className="px-4 py-2.5">Event</th>
                  <th className="px-4 py-2.5">Actor</th>
                  <th className="px-4 py-2.5">Hospital / Ref</th>
                  <th className="px-4 py-2.5 text-right">Occurred at</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {rows.map((r) => {
                  const isOpen = openId === r.id;
                  return (
                    <Fragment key={r.id}>
                      <tr className="hover:bg-subtle/50">
                        <td className="px-4 py-2.5">
                          <button
                            type="button"
                            aria-expanded={isOpen}
                            aria-label="Toggle audit detail"
                            onClick={() => setOpenId(isOpen ? null : r.id)}
                            className="flex h-7 w-7 items-center justify-center rounded text-muted hover:bg-subtle hover:text-ink"
                          >
                            {isOpen ? <ChevronUp className="h-4 w-4" /> : <ChevronDown className="h-4 w-4" />}
                          </button>
                        </td>
                        <td className="px-4 py-2.5">
                          <p className="font-medium text-ink">{r.description || r.action.replace(/_/g, ' ')}</p>
                          <p className="font-mono text-[11px] text-muted">{r.action}</p>
                        </td>
                        <td className="px-4 py-2.5 text-xs text-ink">{r.actor_name || r.actor_id}</td>
                        <td className="px-4 py-2.5 text-xs text-muted">{r.hospital_name || '—'} · <span className="font-mono">{r.patient_ref || '—'}</span></td>
                        <td className="px-4 py-2.5 text-right font-mono text-xs tabular-nums text-muted">{formatDateTimeIst(r.occurred_at)}</td>
                      </tr>
                      {isOpen && (
                        <tr className="bg-canvas/50">
                          <td colSpan={5} className="px-6 py-3">
                            <pre className="overflow-x-auto font-mono text-xs text-ink">
                              {JSON.stringify({ id: r.id, purpose: r.purpose, consent_id: r.consent_id, entry_hash: r.entry_hash, detail: r.detail }, null, 2)}
                            </pre>
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </InsurerLayout>
  );
}
