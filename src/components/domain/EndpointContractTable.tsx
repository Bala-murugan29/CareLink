import { CheckCircle2, Loader2, PlugZap, RefreshCw } from 'lucide-react';
import { useState } from 'react';
import { ApiError } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { insurerApi } from '../../api/insurer';
import { ENDPOINT_CONTRACTS, ENV, type EndpointContract } from '../../config/env';
import { Button } from '../ui/Primitives';

interface PingResult {
  state: 'idle' | 'pending' | 'ok' | 'error';
  detail?: string;
}

export function EndpointContractTable({ serviceFilter }: { serviceFilter: 'hospital' | 'insurer' | 'all' }) {
  const [results, setResults] = useState<Record<string, PingResult>>({});

  const rows = ENDPOINT_CONTRACTS.filter((c) => {
    if (serviceFilter === 'all') return true;
    if (serviceFilter === 'hospital') return c.service === 'hospital' || c.service === 'patient_ext';
    return c.service === 'insurer';
  });

  const runPing = async (contract: EndpointContract) => {
    setResults((prev) => ({ ...prev, [contract.id]: { state: 'pending' } }));
    try {
      if (contract.service === 'insurer') {
        await insurerApi.pingPath(contract.path);
      } else {
        await hospitalApi.pingPath(contract.path);
      }
      setResults((prev) => ({ ...prev, [contract.id]: { state: 'ok', detail: '200 JSON' } }));
    } catch (err) {
      const apiErr = err instanceof ApiError ? err : null;
      setResults((prev) => ({
        ...prev,
        [contract.id]: {
          state: 'error',
          detail: apiErr ? `${apiErr.status || 'ERR'} · ${apiErr.code}` : 'Failed',
        },
      }));
    }
  };

  const runAllPings = () => {
    rows.filter((r) => r.pingable).forEach((r) => void runPing(r));
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-3 rounded-lg border border-line bg-surface p-4 sm:flex-row sm:items-center sm:justify-between">
        <div className="space-y-1 text-xs text-muted">
          {(serviceFilter === 'all' || serviceFilter === 'hospital') && (
            <p className="font-mono">
              <span className="font-sans font-medium text-ink">Hospital base URL:</span> {ENV.hospitalApiBaseUrl}
            </p>
          )}
          {(serviceFilter === 'all' || serviceFilter === 'insurer') && (
            <p className="font-mono">
              <span className="font-sans font-medium text-ink">Insurer base URL:</span> {ENV.insurerApiBaseUrl}
            </p>
          )}
          <p>
            Configure via <code className="font-mono text-ink">VITE_HOSPITAL_API_BASE_URL</code> and{' '}
            <code className="font-mono text-ink">VITE_INSURER_API_BASE_URL</code>. Every request sends{' '}
            <code className="font-mono text-ink">X-Request-Id</code>; writes send{' '}
            <code className="font-mono text-ink">Idempotency-Key</code>.
          </p>
        </div>
        <Button variant="secondary" size="sm" onClick={runAllPings} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
          Ping GET routes
        </Button>
      </div>

      <div className="overflow-x-auto rounded-lg border border-line bg-surface">
        <table className="w-full min-w-[720px] border-collapse text-left text-sm">
          <thead>
            <tr className="border-b border-line bg-canvas/70 text-xs font-medium text-muted">
              <th className="px-4 py-2.5">Method</th>
              <th className="px-4 py-2.5">Path</th>
              <th className="px-4 py-2.5">Purpose</th>
              <th className="px-4 py-2.5">Roles</th>
              <th className="px-4 py-2.5 text-right">Check</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-line">
            {rows.map((row) => {
              const res = results[row.id];
              return (
                <tr key={row.id} className="hover:bg-canvas/40">
                  <td className="px-4 py-2.5 font-mono text-xs font-semibold text-ink">{row.method}</td>
                  <td className="px-4 py-2.5 font-mono text-xs text-ink">
                    {row.path}
                    {row.service === 'patient_ext' && (
                      <span className="ml-2 font-sans text-[11px] font-medium text-warning">Confirm</span>
                    )}
                  </td>
                  <td className="px-4 py-2.5 text-xs text-muted">
                    {row.purpose}
                    {row.requiresIdempotency && <span className="ml-1.5 font-mono text-[11px]">· Idempotency-Key</span>}
                    {row.note && <span className="block text-[11px] text-warning">{row.note}</span>}
                  </td>
                  <td className="px-4 py-2.5 text-xs text-muted">{row.roles}</td>
                  <td className="px-4 py-2.5 text-right">
                    {row.pingable ? (
                      <div className="inline-flex items-center justify-end gap-2">
                        {res?.state === 'ok' && (
                          <span className="inline-flex items-center gap-1 font-mono text-[11px] text-success">
                            <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
                            {res.detail}
                          </span>
                        )}
                        {res?.state === 'error' && (
                          <span className="inline-flex items-center gap-1 font-mono text-[11px] text-muted">
                            <PlugZap className="h-3.5 w-3.5" aria-hidden="true" />
                            {res.detail}
                          </span>
                        )}
                        <button
                          type="button"
                          onClick={() => void runPing(row)}
                          disabled={res?.state === 'pending'}
                          className="inline-flex h-7 items-center gap-1 rounded border border-line-strong px-2 text-xs font-medium text-ink transition-colors hover:bg-subtle disabled:opacity-50"
                        >
                          {res?.state === 'pending' && <Loader2 className="h-3 w-3 animate-spin" aria-hidden="true" />}
                          Ping
                        </button>
                      </div>
                    ) : (
                      <span className="text-xs text-muted">—</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
