import { useState } from 'react';
import { EndpointContractTable } from '../../components/domain/EndpointContractTable';
import { Field, PageIntro, Select, TabBar } from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { InsurerLayout } from './InsurerLayout';

const INSURER_ROLES = [
  { role: 'CLAIMS_OFFICER', perms: 'Inspect review queue, rule trace, and submit independent decisions' },
  { role: 'RISK_ANALYST', perms: 'Inspect fraud/anomaly flags, requests log, and operations metrics' },
  { role: 'INSURER_ADMIN', perms: 'Manage rules, maker-checker versions, thresholds, hospital registry, and public keys' },
  { role: 'AUDITOR', perms: 'Read-only access to A2A message log and audit search' },
];

export function InsurerSettings() {
  const { t, largeText, setLargeText, highContrast, setHighContrast, idleLockMinutes, setIdleLockMinutes } = usePreferences();
  const [tab, setTab] = useState<'integrations' | 'prefs'>('integrations');

  return (
    <InsurerLayout breadcrumbs={[{ label: t('nav.settings') }]}>
      <div className="space-y-6">
        <PageIntro
          title={t('nav.settings')}
          description="Insurer API endpoint contract checklist, role definitions, and workstation preferences."
        />

        <TabBar
          ariaLabel="Insurer settings"
          value={tab}
          onChange={setTab}
          tabs={[
            { value: 'integrations', label: 'API contracts & integration' },
            { value: 'prefs', label: 'Roles & accessibility' },
          ]}
        />

        {tab === 'integrations' ? (
          <EndpointContractTable serviceFilter="insurer" />
        ) : (
          <div className="grid gap-6 lg:grid-cols-12">
            <div className="divide-y divide-line rounded-lg border border-line bg-surface p-5 lg:col-span-7">
              <h2 className="pb-3 text-sm font-semibold text-ink">Insurer RBAC roles</h2>
              {INSURER_ROLES.map((r) => (
                <div key={r.role} className="py-3">
                  <p className="font-mono text-xs font-semibold text-ink">{r.role}</p>
                  <p className="mt-0.5 text-xs text-muted">{r.perms}</p>
                </div>
              ))}
            </div>
            <div className="space-y-4 rounded-lg border border-line bg-surface p-5 lg:col-span-5">
              <h2 className="text-sm font-semibold text-ink">Accessibility & desk lock</h2>
              <label className="flex cursor-pointer items-center justify-between text-sm text-ink">
                <span>Large-text mode</span>
                <input type="checkbox" checked={largeText} onChange={(e) => setLargeText(e.target.checked)} className="h-4 w-4" />
              </label>
              <label className="flex cursor-pointer items-center justify-between text-sm text-ink">
                <span>High-contrast mode</span>
                <input type="checkbox" checked={highContrast} onChange={(e) => setHighContrast(e.target.checked)} className="h-4 w-4" />
              </label>
              <Field label="Auto-lock after inactivity">
                <Select value={String(idleLockMinutes)} onChange={(e) => setIdleLockMinutes(Number(e.target.value))}>
                  <option value="5">5 minutes</option>
                  <option value="15">15 minutes</option>
                  <option value="30">30 minutes</option>
                  <option value="0">Disabled</option>
                </Select>
              </Field>
            </div>
          </div>
        )}
      </div>
    </InsurerLayout>
  );
}
