import { KeyRound, Plus, RefreshCw } from 'lucide-react';
import { useState } from 'react';
import { ApiError } from '../../api/client';
import { insurerApi } from '../../api/insurer';
import { networkStatusMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  ConfirmReasonModal,
  EmptyStatePanel,
  Field,
  Input,
  Modal,
  PageIntro,
  StatusLabel,
  TableSkeleton,
  Textarea,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery } from '../../hooks/useAsyncQuery';
import type { HospitalRegistryEntry } from '../../types/domain';
import { formatDateIst } from '../../utils/format';
import { InsurerLayout } from './InsurerLayout';

export function InsurerHospitalNetwork() {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const query = useAsyncQuery((signal) => insurerApi.listHospitals(signal), []);
  const hospitals = query.data ?? [];

  const [registerOpen, setRegisterOpen] = useState(false);
  const [name, setName] = useState('');
  const [code, setCode] = useState('');
  const [regNo, setRegNo] = useState('');
  const [agentId, setAgentId] = useState('');
  const [cashless, setCashless] = useState(true);
  const [saving, setSaving] = useState(false);

  const [statusTarget, setStatusTarget] = useState<{ hospital: HospitalRegistryEntry; next: 'SUSPENDED' | 'IN_NETWORK' } | null>(null);
  const [keyTarget, setKeyTarget] = useState<HospitalRegistryEntry | null>(null);
  const [keyId, setKeyId] = useState('');
  const [pubKeyPem, setPubKeyPem] = useState('');

  const handleRegister = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || !code.trim()) return;
    setSaving(true);
    try {
      await insurerApi.registerHospital({
        name: name.trim(),
        hospital_code: code.trim(),
        registration_no: regNo.trim(),
        agent_id: agentId.trim(),
        cashless_enabled: cashless,
      });
      pushToast({ tone: 'success', title: 'Hospital registered' });
      setRegisterOpen(false);
      setName(''); setCode(''); setRegNo(''); setAgentId('');
      query.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Registration failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSaving(false);
    }
  };

  const handleToggleCashless = async (h: HospitalRegistryEntry) => {
    try {
      await insurerApi.updateHospitalStatus(h.id, {
        cashless_enabled: !h.cashless_enabled,
        reason: `Cashless ${!h.cashless_enabled ? 'enabled' : 'disabled'} by admin`,
      });
      pushToast({ tone: 'success', title: `Cashless ${!h.cashless_enabled ? 'enabled' : 'disabled'} for ${h.name}` });
      query.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Update failed', detail: err instanceof ApiError ? err.message : undefined });
    }
  };

  const handleStatusConfirm = async (reason: string) => {
    if (!statusTarget) return;
    setSaving(true);
    try {
      await insurerApi.updateHospitalStatus(statusTarget.hospital.id, {
        network_status: statusTarget.next,
        reason,
      });
      pushToast({ tone: 'success', title: `${statusTarget.hospital.name} updated to ${statusTarget.next}` });
      setStatusTarget(null);
      query.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Status update failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSaving(false);
    }
  };

  const handleRegisterKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!keyTarget || !keyId.trim() || !pubKeyPem.trim()) return;
    setSaving(true);
    try {
      await insurerApi.registerHospitalKey(keyTarget.id, {
        key_id: keyId.trim(),
        public_key_pem: pubKeyPem.trim(),
        algorithm: 'ED25519',
      });
      pushToast({ tone: 'success', title: 'Public key registered', detail: keyId.trim() });
      setKeyTarget(null);
      setKeyId('');
      setPubKeyPem('');
      query.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Key registration failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setSaving(false);
    }
  };

  return (
    <InsurerLayout
      breadcrumbs={[{ label: t('nav.hospitalNetwork') }]}
      primaryAction={
        <Button variant="primary" size="sm" onClick={() => setRegisterOpen(true)} icon={<Plus className="h-4 w-4" aria-hidden="true" />}>
          Register hospital
        </Button>
      }
    >
      <div className="space-y-5">
        <PageIntro
          title={t('nav.hospitalNetwork')}
          description="Registered network hospitals, cashless eligibility, and Ed25519 signing keys."
          actions={
            <Button variant="secondary" size="sm" onClick={query.refetch} icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}>
              {t('common.refresh')}
            </Button>
          }
        />

        {query.status === 'loading' ? (
          <TableSkeleton rows={5} cols={6} />
        ) : query.status === 'error' && query.error ? (
          <ApiErrorPanel error={query.error} onRetry={query.refetch} />
        ) : hospitals.length === 0 ? (
          <EmptyStatePanel
            title="No hospitals registered yet"
            description="Register a partner hospital and upload its Ed25519 public key to allow signed A2A verification requests."
            action={<Button variant="primary" onClick={() => setRegisterOpen(true)}>Register hospital</Button>}
          />
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-surface">
            <table className="w-full min-w-[820px] border-collapse text-left text-sm">
              <thead className="bg-canvas/70 text-xs font-medium text-muted">
                <tr className="border-b border-line">
                  <th className="px-4 py-2.5">Hospital</th>
                  <th className="px-4 py-2.5">Network status</th>
                  <th className="px-4 py-2.5">Cashless</th>
                  <th className="px-4 py-2.5">Active key</th>
                  <th className="px-4 py-2.5">Key rotation due</th>
                  <th className="px-4 py-2.5 text-right">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {hospitals.map((h) => {
                  const ns = networkStatusMeta(h.network_status);
                  return (
                    <tr key={h.id} className="hover:bg-subtle/50">
                      <td className="px-4 py-3">
                        <p className="font-medium text-ink">{h.name}</p>
                        <p className="font-mono text-xs text-muted">{h.hospital_code} · {h.agent_id || '—'}</p>
                      </td>
                      <td className="px-4 py-3"><StatusLabel tone={ns.tone} label={ns.label} /></td>
                      <td className="px-4 py-3">
                        <label className="inline-flex cursor-pointer items-center gap-2 text-xs text-ink">
                          <input type="checkbox" checked={h.cashless_enabled} onChange={() => void handleToggleCashless(h)} />
                          {h.cashless_enabled ? 'Enabled' : 'Disabled'}
                        </label>
                      </td>
                      <td className="px-4 py-3 font-mono text-xs text-muted">{h.active_key_id || 'None'}</td>
                      <td className="px-4 py-3 font-mono text-xs tabular-nums text-muted">{formatDateIst(h.key_expires_at)}</td>
                      <td className="px-4 py-3 text-right">
                        <div className="inline-flex items-center gap-2">
                          <Button variant="secondary" size="sm" onClick={() => setKeyTarget(h)} icon={<KeyRound className="h-3.5 w-3.5" aria-hidden="true" />}>
                            Rotate key
                          </Button>
                          {h.network_status === 'SUSPENDED' ? (
                            <Button variant="secondary" size="sm" onClick={() => setStatusTarget({ hospital: h, next: 'IN_NETWORK' })}>
                              Activate
                            </Button>
                          ) : (
                            <Button variant="danger" size="sm" onClick={() => setStatusTarget({ hospital: h, next: 'SUSPENDED' })}>
                              Suspend
                            </Button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>

      <Modal
        open={registerOpen}
        onClose={() => setRegisterOpen(false)}
        title="Register network hospital"
        footer={
          <>
            <Button variant="secondary" onClick={() => setRegisterOpen(false)}>Cancel</Button>
            <Button variant="primary" type="submit" form="reg-hospital-form" loading={saving}>Register</Button>
          </>
        }
      >
        <form id="reg-hospital-form" onSubmit={handleRegister} className="space-y-4">
          <Field label="Hospital name" required><Input value={name} onChange={(e) => setName(e.target.value)} /></Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Hospital code" required><Input value={code} onChange={(e) => setCode(e.target.value)} className="font-mono" /></Field>
            <Field label="Registration number"><Input value={regNo} onChange={(e) => setRegNo(e.target.value)} className="font-mono" /></Field>
          </div>
          <Field label="A2A agent sender ID"><Input value={agentId} onChange={(e) => setAgentId(e.target.value)} className="font-mono" /></Field>
          <label className="inline-flex cursor-pointer items-center gap-2 text-sm text-ink">
            <input type="checkbox" checked={cashless} onChange={(e) => setCashless(e.target.checked)} />
            Cashless enabled
          </label>
        </form>
      </Modal>

      <Modal
        open={Boolean(keyTarget)}
        onClose={() => setKeyTarget(null)}
        title={`Register or rotate key — ${keyTarget?.name || ''}`}
        description="Provide an Ed25519 public key (PEM). Existing keys rotate safely per policy."
        footer={
          <>
            <Button variant="secondary" onClick={() => setKeyTarget(null)}>Cancel</Button>
            <Button variant="primary" type="submit" form="reg-key-form" loading={saving}>Save key</Button>
          </>
        }
      >
        <form id="reg-key-form" onSubmit={handleRegisterKey} className="space-y-4">
          <Field label="Key ID" required><Input value={keyId} onChange={(e) => setKeyId(e.target.value)} placeholder="e.g. key-2026-q4" className="font-mono" /></Field>
          <Field label="Ed25519 public key (PEM)" required>
            <Textarea value={pubKeyPem} onChange={(e) => setPubKeyPem(e.target.value)} rows={4} className="font-mono text-xs" placeholder="-----BEGIN PUBLIC KEY-----" />
          </Field>
        </form>
      </Modal>

      <ConfirmReasonModal
        open={Boolean(statusTarget)}
        onClose={() => setStatusTarget(null)}
        onConfirm={handleStatusConfirm}
        title={statusTarget?.next === 'SUSPENDED' ? `Suspend ${statusTarget.hospital.name}` : `Activate ${statusTarget?.hospital.name}`}
        description={
          statusTarget?.next === 'SUSPENDED'
            ? 'Suspended hospitals receive AUTH_HOSPITAL_SUSPENDED on new A2A requests until reactivated.'
            : 'Restore this hospital to active network status.'
        }
        confirmLabel={statusTarget?.next === 'SUSPENDED' ? 'Suspend hospital' : 'Activate hospital'}
        confirmVariant={statusTarget?.next === 'SUSPENDED' ? 'danger' : 'primary'}
        loading={saving}
      />
    </InsurerLayout>
  );
}
