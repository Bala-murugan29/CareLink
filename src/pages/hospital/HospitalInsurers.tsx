import { Activity, RefreshCw } from 'lucide-react';
import { useState } from 'react';
import { ApiError } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { partnerHealthMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  PageIntro,
  StatusLabel,
  TableSkeleton,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import { formatDateTimeIst } from '../../utils/format';
import { HospitalLayout } from './HospitalLayout';

export function HospitalInsurers() {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const [pingingId, setPingingId] = useState<string | null>(null);

  const query = useAsyncQuery((signal) => hospitalApi.listInsurers(signal), []);
  const partners = query.data ?? [];

  const handleTestPing = async (id: string, name: string) => {
    setPingingId(id);
    try {
      await hospitalApi.listInsurers();
      pushToast({ tone: 'success', title: `Refreshed status for ${name}` });
      query.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Ping failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setPingingId(null);
    }
  };

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.insurers') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.insurers')}
          description="Connected insurer agents, supported A2A schema versions, and health status."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} loading={query.isRefetching} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        {query.status === 'loading' ? (
          <TableSkeleton rows={4} cols={5} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : partners.length === 0 ? (
          <EmptyStatePanel title="No insurer partners configured" description="Configure partner agent endpoints and public keys on the Hospital Agent backend." />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[700px] border-collapse text-left text-sm">
              <thead>
                <tr className="border-b border-line bg-canvas/70 text-xs font-medium text-muted">
                  <th className="px-4 py-2.5">Insurer</th>
                  <th className="px-4 py-2.5">Health</th>
                  <th className="px-4 py-2.5">Schema versions</th>
                  <th className="px-4 py-2.5">Last checked</th>
                  <th className="px-4 py-2.5 text-right">Action</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {partners.map((p) => {
                  const hm = partnerHealthMeta(p.health_status);
                  return (
                    <tr key={p.id} className="hover:bg-subtle/50">
                      <td className="px-4 py-3">
                        <p className="font-medium text-ink">{p.name}</p>
                        <p className="font-mono text-xs text-muted">{p.agent_id || p.id}</p>
                      </td>
                      <td className="px-4 py-3">
                        <StatusLabel tone={hm.tone} label={hm.label} />
                      </td>
                      <td className="px-4 py-3 font-mono text-xs text-muted">
                        {p.supports_versions?.join(', ') || '1.0'}
                      </td>
                      <td className="px-4 py-3 font-mono text-xs tabular-nums text-muted">
                        {formatDateTimeIst(p.last_health_at)}
                      </td>
                      <td className="px-4 py-3 text-right">
                        <Button
                          variant="secondary"
                          size="sm"
                          loading={pingingId === p.id}
                          onClick={() => void handleTestPing(p.id, p.name)}
                          icon={<Activity className="h-3.5 w-3.5" aria-hidden="true" />}
                        >
                          Test ping
                        </Button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </HospitalLayout>
  );
}
