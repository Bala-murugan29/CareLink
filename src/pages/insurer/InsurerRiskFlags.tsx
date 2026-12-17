import { RefreshCw } from 'lucide-react';
import { useState } from 'react';
import { insurerApi } from '../../api/insurer';
import {
  ApiErrorPanel,
  Button,
  EmptyStatePanel,
  PageIntro,
  Select,
  StatusLabel,
  TableSkeleton,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import { formatDateTimeIst, humanizeReasonCode } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

export function InsurerRiskFlags() {
  const { t } = usePreferences();
  const [flagType, setFlagType] = useState('');

  const query = useAsyncQuery((signal) => insurerApi.listFlags({ flag_type: flagType || undefined }, signal), [flagType]);
  const flags = query.data ?? [];

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.riskFlags') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.riskFlags')}
          description="Duplicate claim, identity mismatch, unusual pattern, and hospital outlier flags."
          actions={
            <div className="flex items-center gap-2">
              <Select aria-label="Flag type" value={flagType} onChange={(e) => setFlagType(e.target.value)} className="w-auto min-w-[180px]">
                <option value="">All flag types</option>
                <option value="DUPLICATE_CLAIM">Duplicate claim</option>
                <option value="IDENTITY_MISMATCH">Identity mismatch</option>
                <option value="UNUSUAL_PATTERN">Unusual pattern</option>
                <option value="HOSPITAL_OUTLIER">Hospital outlier</option>
              </Select>
              <Button variant="secondary" size="sm" onClick={query.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
                {t('common.refresh')}
              </Button>
            </div>
          }
        />

        {query.status === 'loading' ? (
          <TableSkeleton rows={5} cols={5} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : flags.length === 0 ? (
          <EmptyStatePanel title="No risk flags raised" description="Anomaly signals detected by the insurer risk engine appear here." />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[700px] border-collapse text-left text-sm">
              <thead className="bg-canvas/70 text-xs font-medium text-muted">
                <tr className="border-b border-line">
                  <th className="px-4 py-2.5">Flag type</th>
                  <th className="px-4 py-2.5">Hospital / Case</th>
                  <th className="px-4 py-2.5 text-right">Score</th>
                  <th className="px-4 py-2.5">Review state</th>
                  <th className="px-4 py-2.5 text-right">Flagged at</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {flags.map((f) => (
                  <tr key={f.id} className="hover:bg-subtle/50">
                    <td className="px-4 py-3 text-sm font-medium text-ink">{humanizeReasonCode(f.flag_type)}</td>
                    <td className="px-4 py-3 text-xs text-muted">
                      {f.hospital_name || '—'} · <span className="font-mono">{f.preauth_case_id.slice(0, 10)}</span>
                    </td>
                    <td className="px-4 py-3 text-right font-mono text-xs font-semibold tabular-nums text-ink">{f.score.toFixed(2)}</td>
                    <td className="px-4 py-3">
                      <StatusLabel tone={f.reviewed_at ? 'success' : 'warning'} label={f.reviewed_at ? 'Reviewed' : 'Needs review'} />
                    </td>
                    <td className="px-4 py-3 text-right font-mono text-xs tabular-nums text-muted">{formatDateTimeIst(f.created_at)}</td>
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
