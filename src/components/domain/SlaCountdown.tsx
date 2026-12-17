import { AlertTriangle, Clock } from 'lucide-react';
import { getSlaInfo } from '../../utils/format';

export function SlaCountdown({ dueIso, nowMs, className = '' }: { dueIso: string; nowMs: number; className?: string }) {
  const info = getSlaInfo(dueIso, nowMs);
  const color =
    info.state === 'breached' ? 'text-danger' : info.state === 'warn' ? 'text-warning' : 'text-muted';
  const Icon = info.state === 'breached' ? AlertTriangle : Clock;

  return (
    <span className={`inline-flex items-center gap-1.5 whitespace-nowrap font-mono text-xs font-medium tabular-nums ${color} ${className}`}>
      <Icon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
      <span>{info.label}</span>
    </span>
  );
}
