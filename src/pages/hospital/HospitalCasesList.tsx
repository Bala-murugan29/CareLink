import { ArrowRight, RefreshCw, Search } from 'lucide-react';
import { useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { hospitalApi } from '../../api/hospital';
import { caseStateMeta, eligibilityMeta, urgencyMeta } from '../../components/domain/statusHelpers';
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
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import { formatDateTimeIst, formatInrMinor, maskPatientName, maskPolicyNumber } from '../../utils/format';
import { HospitalLayout } from './HospitalLayout';

export function HospitalCasesList() {
  const { t } = usePreferences();
  const navigate = useNavigate();

  const [statusFilter, setStatusFilter] = useState('');
  const [urgencyFilter, setUrgencyFilter] = useState('');
  const [dateFilter, setDateFilter] = useState('');
  const [search, setSearch] = useState('');
  const [directId, setDirectId] = useState('');

  const query = useAsyncQuery(
    (signal) =>
      hospitalApi.listCases({
        status: statusFilter || undefined,
        urgency: urgencyFilter || undefined,
        date: dateFilter || undefined,
        q: search.trim() || undefined,
        signal,
      }),
    [statusFilter, urgencyFilter, dateFilter, search],
  );

  const cases = query.data ?? [];

  const handleOpenDirect = (e: React.FormEvent) => {
    e.preventDefault();
    const id = directId.trim();
    if (!id) return;
    navigate(`/hospital/cases/${encodeURIComponent(id)}`);
  };

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.cases') }]}>
      <div className="space-y-5">
        <PageIntro
          title={t('nav.cases')}
          description="Search and filter verification cases across all states."
          actions={
            <Button
              variant="secondary"
              size="sm"
              onClick={query.refetch}
              loading={query.isRefetching}
              icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}
            >
              {t('common.refresh')}
            </Button>
          }
        />

        <div className="flex flex-col gap-3 rounded-lg border border-line bg-surface p-4 lg:flex-row lg:items-center lg:justify-between">
          <div className="flex flex-1 flex-wrap items-center gap-3">
            <div className="relative min-w-[200px] flex-1 sm:max-w-xs">
              <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted" aria-hidden="true" />
              <Input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search policy or patient…"
                className="pl-9"
              />
            </div>
            <SegmentedControl
              ariaLabel="Urgency"
              value={urgencyFilter || 'ALL'}
              onChange={(v) => setUrgencyFilter(v === 'ALL' ? '' : v)}
              options={[
                { value: 'ALL', label: 'All' },
                { value: 'EMERGENCY', label: 'Emergency' },
                { value: 'URGENT', label: 'Urgent' },
                { value: 'PLANNED', label: 'Planned' },
              ]}
            />
            <Select
              aria-label="Case state"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              className="w-auto min-w-[160px]"
            >
              <option value="">All states</option>
              <option value="ELIGIBILITY_SENT">Verifying</option>
              <option value="ELIGIBILITY_RECEIVED">Eligibility received</option>
              <option value="PREAUTH_SENT">Pre-auth sent</option>
              <option value="ESCALATED">Needs attention</option>
              <option value="RESOLVED">Resolved</option>
              <option value="CLOSED">Closed</option>
            </Select>
            <Input
              type="date"
              aria-label="Filter by date"
              value={dateFilter}
              onChange={(e) => setDateFilter(e.target.value)}
              className="w-auto"
            />
          </div>

          <form onSubmit={handleOpenDirect} className="flex items-center gap-2 border-t border-line pt-3 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-3">
            <Input
              value={directId}
              onChange={(e) => setDirectId(e.target.value)}
              placeholder="Open case ID…"
              className="w-40 font-mono text-xs"
            />
            <Button variant="secondary" size="sm" type="submit" icon={<ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />}>
              Open
            </Button>
          </form>
        </div>

        {query.status === 'loading' ? (
          <TableSkeleton rows={6} cols={6} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : cases.length === 0 ? (
          <EmptyStatePanel
            title={t('empty.noCases')}
            description="New verifications appear here as soon as they are created at the admission desk or synced from your HIS."
            action={
              <Button variant="primary" onClick={() => navigate('/hospital/verify')}>
                {t('nav.newVerification')}
              </Button>
            }
          />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[820px] border-collapse text-left text-sm">
              <thead className="sticky top-0 bg-canvas/80 backdrop-blur-sm">
                <tr className="border-b border-line text-xs font-medium text-muted">
                  <th className="px-4 py-2.5">Patient & policy</th>
                  <th className="px-4 py-2.5">Insurer</th>
                  <th className="px-4 py-2.5">Urgency</th>
                  <th className="px-4 py-2.5">Eligibility</th>
                  <th className="px-4 py-2.5">State</th>
                  <th className="px-4 py-2.5 text-right">Balance cover</th>
                  <th className="px-4 py-2.5 text-right">Created</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {cases.map((c) => {
                  const urg = urgencyMeta(c.urgency);
                  const elig = eligibilityMeta(c.eligibility?.status);
                  const st = caseStateMeta(c.state);
                  return (
                    <tr key={c.case_id} className="hover:bg-subtle/50">
                      <td className="px-4 py-2.5">
                        <Link to={`/hospital/cases/${encodeURIComponent(c.case_id)}`} className="font-medium text-ink hover:text-primary">
                          {maskPatientName(c.patient_name)}
                        </Link>
                        <div className="font-mono text-xs text-muted">{maskPolicyNumber(c.policy_number)}</div>
                      </td>
                      <td className="px-4 py-2.5 text-xs text-ink">{c.insurer_name || c.insurer_id}</td>
                      <td className="px-4 py-2.5">
                        <StatusLabel tone={urg.tone} label={urg.label} />
                      </td>
                      <td className="px-4 py-2.5">
                        <StatusLabel tone={elig.tone} label={elig.label} />
                      </td>
                      <td className="px-4 py-2.5">
                        <StatusLabel tone={st.tone} label={st.label} />
                      </td>
                      <td className="px-4 py-2.5 text-right font-mono text-xs tabular-nums text-ink">
                        {formatInrMinor(c.eligibility?.balance_sum_insured_minor)}
                      </td>
                      <td className="px-4 py-2.5 text-right font-mono text-xs tabular-nums text-muted">
                        {formatDateTimeIst(c.created_at)}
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
