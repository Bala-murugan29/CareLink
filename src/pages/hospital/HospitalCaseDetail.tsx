import {
  ArrowLeft,
  ArrowRight,
  FileText,
  Lock,
  RefreshCw,
  ShieldAlert,
  Upload,
  Wifi,
  WifiOff,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Link, useParams } from 'react-router-dom';
import { ApiError, subscribeCaseUpdates, type WsConnectionState } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { MaskedValue } from '../../components/domain/MaskedValue';
import { VerificationResultBanner } from '../../components/domain/VerificationResultBanner';
import { preauthDecisionMeta, urgencyMeta } from '../../components/domain/statusHelpers';
import {
  ApiErrorPanel,
  Button,
  ConfirmReasonModal,
  EmptyStatePanel,
  Field,
  Input,
  Select,
  Skeleton,
  StatusLabel,
  TabBar,
  Textarea,
} from '../../components/ui/Primitives';
import { useAuth } from '../../context/AuthContext';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useNow } from '../../hooks/useAsyncQuery';
import type { DocumentKind } from '../../types/domain';
import {
  formatBytes,
  formatDateIst,
  formatDateTimeIst,
  formatInrMinor,
  formatTimeIst,
  maskPatientName,
  maskPhone,
  maskPolicyNumber,
  parseInrToMinor,
} from '../../utils/format';
import { HospitalLayout } from './HospitalLayout';

type DetailTab = 'result' | 'preauth' | 'documents' | 'timeline' | 'audit';

export function HospitalCaseDetail() {
  const { caseId = '' } = useParams();
  const { hasRole } = useAuth();
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const now = useNow(1000, true);
  const uploadRef = useRef<HTMLInputElement>(null);

  const [tab, setTab] = useState<DetailTab>('result');
  const [wsState, setWsState] = useState<WsConnectionState>('disconnected');
  const [reverifyLoading, setReverifyLoading] = useState(false);
  const [overrideOpen, setOverrideOpen] = useState(false);
  const [overrideLoading, setOverrideLoading] = useState(false);
  const [overrideError, setOverrideError] = useState<string | null>(null);

  // Pre-auth stepper state
  const [paStep, setPaStep] = useState<1 | 2 | 3>(1);
  const [paProcedures, setPaProcedures] = useState('');
  const [paDiagnoses, setPaDiagnoses] = useState('');
  const [paEstimateInr, setPaEstimateInr] = useState('');
  const [paStayDays, setPaStayDays] = useState('2');
  const [paDoctorReg, setPaDoctorReg] = useState('');
  const [paSummary, setPaSummary] = useState('');
  const [paSubmitting, setPaSubmitting] = useState(false);
  const [paError, setPaError] = useState<string | null>(null);

  // Document upload state
  const [docKind, setDocKind] = useState<DocumentKind>('ADMISSION_NOTE');
  const [uploading, setUploading] = useState(false);

  const canAudit = hasRole(['AUDITOR', 'HOSPITAL_ADMIN']);
  const canPreauth = hasRole(['BILLING_EXEC', 'HOSPITAL_ADMIN']);
  const canOverride = hasRole(['BILLING_EXEC', 'HOSPITAL_ADMIN', 'ADMISSION_CLERK']);
  const canUpload = hasRole(['ADMISSION_CLERK', 'BILLING_EXEC', 'HOSPITAL_ADMIN']);

  const [shouldPoll, setShouldPoll] = useState(false);

  const caseQuery = useAsyncQuery(
    (signal) => hospitalApi.getCase(caseId, signal),
    [caseId],
    { enabled: Boolean(caseId), pollIntervalMs: shouldPoll ? 5000 : undefined },
  );

  useEffect(() => {
    const st = caseQuery.data?.state;
    const active = st === 'ELIGIBILITY_SENT' || st === 'PREAUTH_SENT' || st === 'CONSENT_OK';
    setShouldPoll(Boolean(active && wsState === 'disconnected' && caseQuery.status === 'success'));
  }, [caseQuery.data?.state, caseQuery.status, wsState]);

  const auditQuery = useAsyncQuery(
    (signal) => hospitalApi.getCaseAudit(caseId, signal),
    [caseId],
    { enabled: Boolean(caseId) && tab === 'audit' && canAudit },
  );

  useEffect(() => {
    if (!caseId) return;
    return subscribeCaseUpdates({
      caseId,
      onStateChange: setWsState,
      onEvent: (ev) => {
        if (!ev.case_id || ev.case_id === caseId) {
          caseQuery.refetch();
        }
      },
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [caseId]);

  const vCase = caseQuery.data;

  const handleReverify = async () => {
    setReverifyLoading(true);
    try {
      await hospitalApi.reverifyEligibility(caseId);
      pushToast({ tone: 'info', title: 'Re-verification started' });
      caseQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Re-verification failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setReverifyLoading(false);
    }
  };

  const handleOverride = async (reason: string) => {
    setOverrideLoading(true);
    setOverrideError(null);
    try {
      await hospitalApi.emergencyOverride(caseId, reason);
      setOverrideOpen(false);
      pushToast({ tone: 'warning', title: 'Emergency protocol recorded', detail: 'Reason stamped and logged for audit.' });
      caseQuery.refetch();
    } catch (err) {
      setOverrideError(err instanceof ApiError ? err.message : 'Could not log override.');
    } finally {
      setOverrideLoading(false);
    }
  };

  const handleSubmitPreauth = async (e: React.FormEvent) => {
    e.preventDefault();
    setPaError(null);
    const estimateMinor = parseInrToMinor(paEstimateInr);
    if (!estimateMinor || estimateMinor <= 0) {
      setPaError('Enter a valid estimated amount in INR.');
      return;
    }
    if (!paProcedures.trim()) {
      setPaError('Enter at least one procedure code or name.');
      return;
    }
    setPaSubmitting(true);
    try {
      await hospitalApi.submitPreAuth(caseId, {
        case_id: caseId,
        eligibility_ref: vCase?.eligibility?.eligibility_ref || caseId,
        procedure_codes: paProcedures.split(',').map((s) => s.trim()).filter(Boolean),
        diagnosis_codes: paDiagnoses.split(',').map((s) => s.trim()).filter(Boolean),
        estimated_amount_minor: estimateMinor,
        expected_stay_days: Math.max(1, Number(paStayDays) || 1),
        treating_doctor_reg_no: paDoctorReg.trim(),
        clinical_summary: paSummary.trim(),
        documents: (vCase?.documents ?? []).map((d) => d.id),
        emergency_flag: vCase?.urgency === 'EMERGENCY',
      });
      pushToast({ tone: 'success', title: 'Pre-authorization submitted' });
      setPaStep(1);
      caseQuery.refetch();
    } catch (err) {
      setPaError(err instanceof ApiError ? err.message : 'Failed to submit pre-authorization.');
    } finally {
      setPaSubmitting(false);
    }
  };

  const handleUpload = async (file: File | undefined) => {
    if (!file) return;
    setUploading(true);
    try {
      await hospitalApi.uploadDocument(caseId, file, docKind);
      pushToast({ tone: 'success', title: 'Document uploaded', detail: file.name });
      caseQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Upload failed', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setUploading(false);
      if (uploadRef.current) uploadRef.current.value = '';
    }
  };

  return (
    <HospitalLayout
      breadcrumbs={[
        { label: t('nav.cases'), to: '/hospital/cases' },
        { label: caseId.slice(0, 13) || 'Case' },
      ]}
    >
      <div className="space-y-6">
        <div className="no-print flex flex-wrap items-center justify-between gap-3">
          <Link to="/hospital/cases" className="inline-flex items-center gap-1.5 text-sm font-medium text-muted hover:text-ink">
            <ArrowLeft className="h-4 w-4" aria-hidden="true" />
            Back to cases
          </Link>
          <div className="flex items-center gap-3">
            <span className="inline-flex items-center gap-1.5 text-xs text-muted">
              {wsState === 'connected' ? (
                <Wifi className="h-3.5 w-3.5 text-success" aria-hidden="true" />
              ) : (
                <WifiOff className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              {wsState === 'connected' ? 'Live updates' : 'Manual refresh'}
            </span>
            <Button
              variant="secondary"
              size="sm"
              onClick={caseQuery.refetch}
              loading={caseQuery.isRefetching}
              icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />}
            >
              {t('common.refresh')}
            </Button>
          </div>
        </div>

        {caseQuery.status === 'loading' ? (
          <div className="space-y-4">
            <Skeleton className="h-48 w-full rounded-lg" />
            <Skeleton className="h-10 w-80" />
            <Skeleton className="h-56 w-full rounded-lg" />
          </div>
        ) : caseQuery.status === 'error' && caseQuery.error ? (
          <ApiErrorPanel
            error={caseQuery.error}
            onRetry={caseQuery.refetch}
            title={`Could not load case ${caseId}`}
          />
        ) : !vCase ? (
          <EmptyStatePanel title="Case not found" description="Verify the case identifier and try again." />
        ) : (
          <>
            {/* Compact header strip */}
            <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-ink">
              <h1 className="text-lg font-semibold">
                <MaskedValue masked={maskPatientName(vCase.patient_name)} raw={vCase.patient_name} fieldLabel="Patient name" caseId={vCase.case_id} />
              </h1>
              <span aria-hidden="true" className="text-muted">·</span>
              <span className="text-muted">
                Policy{' '}
                <MaskedValue
                  masked={maskPolicyNumber(vCase.policy_number)}
                  raw={vCase.policy_number}
                  fieldLabel="Policy number"
                  caseId={vCase.case_id}
                  mono
                  className="text-ink"
                />
              </span>
              <span aria-hidden="true" className="text-muted">·</span>
              <span>{vCase.insurer_name || vCase.insurer_id}</span>
              <span aria-hidden="true" className="text-muted">·</span>
              <StatusLabel tone={urgencyMeta(vCase.urgency).tone} label={urgencyMeta(vCase.urgency).label} />
            </div>

            {vCase.outcome === 'EMERGENCY_OVERRIDE' && (
              <div className="flex items-start gap-3 rounded-lg border border-warning-line bg-warning-soft p-4 text-sm">
                <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-warning-icon" aria-hidden="true" />
                <div>
                  <p className="font-semibold text-warning">Proceeding under emergency protocol</p>
                  <p className="mt-0.5 text-xs text-ink">
                    {vCase.override_reason || 'Logged emergency override.'}
                    {vCase.override_by ? ` · By ${vCase.override_by}` : ''}
                    {vCase.override_at ? ` · ${formatDateTimeIst(vCase.override_at)}` : ''}
                  </p>
                </div>
              </div>
            )}

            <VerificationResultBanner
              vCase={vCase}
              nowMs={now}
              canPreauth={canPreauth}
              canOverride={canOverride}
              reverifyLoading={reverifyLoading}
              onRequestPreauth={() => setTab('preauth')}
              onReverify={() => void handleReverify()}
              onEmergencyOverride={() => setOverrideOpen(true)}
              onPrint={() => window.print()}
            />

            <TabBar
              ariaLabel="Case sections"
              value={tab}
              onChange={setTab}
              tabs={[
                { value: 'result', label: 'Result' },
                { value: 'preauth', label: 'Pre-auth' },
                { value: 'documents', label: 'Documents', count: vCase.documents?.length ?? 0 },
                { value: 'timeline', label: 'Timeline', count: vCase.timeline?.length ?? 0 },
                { value: 'audit', label: canAudit ? 'Audit' : 'Audit (restricted)', disabled: !canAudit },
              ]}
            />

            {tab === 'result' && (
              <div className="grid gap-6 rounded-lg border border-line bg-surface p-6 md:grid-cols-2">
                <div className="space-y-3">
                  <h2 className="text-sm font-semibold text-ink">Patient & admission</h2>
                  <dl className="space-y-3 text-sm">
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Case ID</dt>
                      <dd className="font-mono text-xs text-ink">{vCase.case_id}</dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Date of birth</dt>
                      <dd className="font-mono text-xs text-ink">{formatDateIst(vCase.date_of_birth)}</dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Phone</dt>
                      <dd>
                        <MaskedValue masked={maskPhone(vCase.phone)} raw={vCase.phone} fieldLabel="Phone number" caseId={vCase.case_id} mono />
                      </dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Service category</dt>
                      <dd className="text-ink">{vCase.service_category}</dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Admission time</dt>
                      <dd className="font-mono text-xs text-ink">{formatDateTimeIst(vCase.admission_datetime)}</dd>
                    </div>
                  </dl>
                </div>

                <div className="space-y-3">
                  <h2 className="text-sm font-semibold text-ink">Coverage & consent</h2>
                  <dl className="space-y-3 text-sm">
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Consent method</dt>
                      <dd className="text-ink">{vCase.consent?.method.replace(/_/g, ' ') || '—'}</dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Consent granted</dt>
                      <dd className="font-mono text-xs text-ink">{formatDateTimeIst(vCase.consent?.granted_at)}</dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Room-rent limit</dt>
                      <dd className="font-mono text-xs text-ink">{formatInrMinor(vCase.eligibility?.room_rent_limit_minor)}</dd>
                    </div>
                    <div className="flex justify-between gap-4 border-t border-line pt-2.5">
                      <dt className="text-muted">Valid until</dt>
                      <dd className="font-mono text-xs text-ink">{formatDateTimeIst(vCase.eligibility?.valid_until)}</dd>
                    </div>
                  </dl>
                </div>
              </div>
            )}

            {tab === 'preauth' && (
              <div className="space-y-5">
                {vCase.preauth && (
                  <div className="rounded-lg border border-line bg-surface p-6">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div>
                        <h2 className="text-base font-semibold text-ink">Pre-authorization decision</h2>
                        <p className="font-mono text-xs text-muted">Ref: {vCase.preauth.preauth_id}</p>
                      </div>
                      <StatusLabel
                        tone={preauthDecisionMeta(vCase.preauth.decision).tone}
                        label={preauthDecisionMeta(vCase.preauth.decision).label}
                      />
                    </div>
                    <dl className="mt-4 grid gap-4 border-t border-line pt-4 sm:grid-cols-4 text-sm">
                      <div>
                        <dt className="text-xs text-muted">Approved amount</dt>
                        <dd className="mt-0.5 font-mono font-semibold tabular-nums">{formatInrMinor(vCase.preauth.approved_amount_minor)}</dd>
                      </div>
                      <div>
                        <dt className="text-xs text-muted">Validity window</dt>
                        <dd className="mt-0.5 font-mono text-xs tabular-nums">
                          {formatDateIst(vCase.preauth.valid_from)} – {formatDateIst(vCase.preauth.valid_to)}
                        </dd>
                      </div>
                      <div>
                        <dt className="text-xs text-muted">Source</dt>
                        <dd className="mt-0.5">{vCase.preauth.decision_source === 'AUTO_RULES' ? 'Automated rules' : 'Human reviewed'}</dd>
                      </div>
                      <div>
                        <dt className="text-xs text-muted">Next action</dt>
                        <dd className="mt-0.5">{vCase.preauth.next_action.replace(/_/g, ' ')}</dd>
                      </div>
                    </dl>
                    {vCase.preauth.conditions.length > 0 && (
                      <div className="mt-4 border-t border-line pt-3 text-xs text-ink">
                        <span className="font-semibold">Conditions:</span> {vCase.preauth.conditions.join(' · ')}
                      </div>
                    )}
                    {vCase.preauth.requested_documents && vCase.preauth.requested_documents.length > 0 && (
                      <div className="mt-4 border-t border-line pt-3">
                        <p className="text-xs font-semibold text-warning">Additional documents requested by insurer</p>
                        <ul className="mt-2 space-y-1.5 text-sm">
                          {vCase.preauth.requested_documents.map((doc) => (
                            <li key={doc} className="flex items-center justify-between gap-2">
                              <span>{doc}</span>
                              {canUpload && (
                                <Button variant="secondary" size="sm" onClick={() => setTab('documents')}>
                                  Upload
                                </Button>
                              )}
                            </li>
                          ))}
                        </ul>
                      </div>
                    )}
                  </div>
                )}

                {canPreauth ? (
                  <form onSubmit={handleSubmitPreauth} className="rounded-lg border border-line bg-surface p-6 space-y-5">
                    <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line pb-4">
                      <div>
                        <h2 className="text-base font-semibold text-ink">Submit pre-authorization request</h2>
                        <p className="text-xs text-muted">Step {paStep} of 3 · {paStep === 1 ? 'Procedure & estimate' : paStep === 2 ? 'Clinical summary' : 'Review & send'}</p>
                      </div>
                      <div className="flex items-center gap-2 font-mono text-xs text-muted">
                        <span className={paStep === 1 ? 'font-semibold text-primary' : ''}>1. Procedure</span>
                        <span>/</span>
                        <span className={paStep === 2 ? 'font-semibold text-primary' : ''}>2. Clinical</span>
                        <span>/</span>
                        <span className={paStep === 3 ? 'font-semibold text-primary' : ''}>3. Confirm</span>
                      </div>
                    </div>

                    {paStep === 1 && (
                      <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Procedure codes (comma-separated)" required>
                          <Input value={paProcedures} onChange={(e) => setPaProcedures(e.target.value)} placeholder="e.g. PTCA-01" className="font-mono" />
                        </Field>
                        <Field label="ICD-10 diagnosis codes (comma-separated)">
                          <Input value={paDiagnoses} onChange={(e) => setPaDiagnoses(e.target.value)} placeholder="e.g. I21.9" className="font-mono" />
                        </Field>
                        <Field label="Estimated cost (INR)" required hint="Converted to integer paise when sent to the backend.">
                          <Input value={paEstimateInr} onChange={(e) => setPaEstimateInr(e.target.value)} placeholder="e.g. 250000" inputMode="decimal" className="font-mono" />
                        </Field>
                        <Field label="Expected stay (days)">
                          <Input type="number" min={1} max={180} value={paStayDays} onChange={(e) => setPaStayDays(e.target.value)} className="font-mono" />
                        </Field>
                      </div>
                    )}

                    {paStep === 2 && (
                      <div className="space-y-4">
                        <Field label="Treating doctor registration number">
                          <Input value={paDoctorReg} onChange={(e) => setPaDoctorReg(e.target.value)} placeholder="MCI / NMC registration no." className="font-mono" />
                        </Field>
                        <Field label="Short structured clinical summary">
                          <Textarea value={paSummary} onChange={(e) => setPaSummary(e.target.value)} rows={4} placeholder="Presenting complaint, planned procedure, and stabilization notes…" />
                        </Field>
                      </div>
                    )}

                    {paStep === 3 && (
                      <dl className="grid gap-3 text-sm sm:grid-cols-2">
                        <div>
                          <dt className="text-xs text-muted">Procedures</dt>
                          <dd className="font-mono">{paProcedures || '—'}</dd>
                        </div>
                        <div>
                          <dt className="text-xs text-muted">Estimated cost</dt>
                          <dd className="font-mono font-semibold">{formatInrMinor(parseInrToMinor(paEstimateInr))}</dd>
                        </div>
                        <div>
                          <dt className="text-xs text-muted">Expected stay</dt>
                          <dd>{paStayDays} days</dd>
                        </div>
                        <div>
                          <dt className="text-xs text-muted">Attached documents</dt>
                          <dd>{vCase.documents?.length ?? 0} file(s)</dd>
                        </div>
                      </dl>
                    )}

                    {paError && <p role="alert" className="text-xs font-medium text-danger">{paError}</p>}

                    <div className="flex items-center justify-between border-t border-line pt-4">
                      <Button variant="secondary" disabled={paStep === 1} onClick={() => setPaStep((s) => (s > 1 ? ((s - 1) as 1 | 2 | 3) : s))}>
                        Previous
                      </Button>
                      {paStep < 3 ? (
                        <Button variant="primary" onClick={() => setPaStep((s) => (s + 1) as 1 | 2 | 3)} icon={<ArrowRight className="h-4 w-4" aria-hidden="true" />}>
                          Next step
                        </Button>
                      ) : (
                        <Button variant="primary" type="submit" loading={paSubmitting}>
                          Send pre-authorization
                        </Button>
                      )}
                    </div>
                  </form>
                ) : (
                  <EmptyStatePanel
                    title="Pre-authorization submission restricted"
                    description="Only Billing / TPA executives and Hospital administrators can submit pre-authorization requests."
                    icon={<Lock className="h-5 w-5" />}
                  />
                )}
              </div>
            )}

            {tab === 'documents' && (
              <div className="space-y-5">
                {canUpload && (
                  <div className="flex flex-col gap-3 rounded-lg border border-dashed border-line-strong bg-surface p-5 sm:flex-row sm:items-end sm:justify-between">
                    <div className="flex flex-wrap items-end gap-3">
                      <Field label="Document type" className="w-48">
                        <Select value={docKind} onChange={(e) => setDocKind(e.target.value as DocumentKind)}>
                          <option value="POLICY_CARD">Policy card</option>
                          <option value="ID_PROOF">ID proof</option>
                          <option value="ADMISSION_NOTE">Admission note</option>
                          <option value="LAB_REPORT">Lab report</option>
                          <option value="OTHER">Other</option>
                        </Select>
                      </Field>
                      <input
                        ref={uploadRef}
                        type="file"
                        accept="image/*,application/pdf"
                        className="sr-only"
                        onChange={(e) => void handleUpload(e.target.files?.[0])}
                      />
                      <Button variant="primary" loading={uploading} onClick={() => uploadRef.current?.click()} icon={<Upload className="h-4 w-4" aria-hidden="true" />}>
                        Upload document
                      </Button>
                    </div>
                    <p className="text-xs text-muted">Multipart upload to POST /cases/{'{case_id}'}/documents.</p>
                  </div>
                )}

                {!vCase.documents || vCase.documents.length === 0 ? (
                  <EmptyStatePanel title="No documents attached yet" description="Upload a policy card, ID proof, admission note, or lab report when needed." />
                ) : (
                  <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                    {vCase.documents.map((doc) => (
                      <div key={doc.id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm">
                        <div className="flex items-center gap-3">
                          <FileText className="h-4 w-4 text-muted" aria-hidden="true" />
                          <div>
                            <p className="font-medium text-ink">{doc.file_name || doc.kind.replace(/_/g, ' ')}</p>
                            <p className="text-xs text-muted">
                              {doc.kind.replace(/_/g, ' ')} · {formatBytes(doc.size_bytes)} · {formatDateTimeIst(doc.uploaded_at)}
                            </p>
                          </div>
                        </div>
                        {doc.extraction_confidence !== undefined && (
                          <span className="font-mono text-xs tabular-nums text-muted">
                            OCR {(doc.extraction_confidence * 100).toFixed(0)}%
                          </span>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {tab === 'timeline' && (
              !vCase.timeline || vCase.timeline.length === 0 ? (
                <EmptyStatePanel title="No timeline events recorded yet" />
              ) : (
                <ol className="divide-y divide-line rounded-lg border border-line bg-surface">
                  {vCase.timeline.map((ev) => (
                    <li key={ev.id} className="flex flex-col gap-1 px-5 py-3.5 sm:flex-row sm:items-center sm:justify-between">
                      <div>
                        <p className="text-sm font-medium text-ink">
                          {ev.summary || `${ev.actor_type.replace(/_/g, ' ')} → ${ev.to_state.replace(/_/g, ' ')}`}
                        </p>
                        <p className="text-xs text-muted">
                          {ev.direction ? `${ev.direction === 'OUT' ? 'Outbound' : 'Inbound'} · ` : ''}
                          {ev.message_type || ev.to_state}
                          {ev.status ? ` · ${ev.status}` : ''}
                        </p>
                      </div>
                      <span className="font-mono text-xs tabular-nums text-muted">{formatTimeIst(ev.created_at)}</span>
                    </li>
                  ))}
                </ol>
              )
            )}

            {tab === 'audit' && canAudit && (
              auditQuery.status === 'loading' ? (
                <Skeleton className="h-40 w-full rounded-lg" />
              ) : auditQuery.status === 'error' && auditQuery.error ? (
                <ApiErrorPanel error={auditQuery.error} onRetry={auditQuery.refetch} />
              ) : !auditQuery.data || auditQuery.data.length === 0 ? (
                <EmptyStatePanel title="No audit entries returned" />
              ) : (
                <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                  {auditQuery.data.map((entry) => (
                    <div key={entry.id} className="flex flex-col gap-1 px-5 py-3.5 text-sm sm:flex-row sm:items-center sm:justify-between">
                      <div>
                        <p className="font-medium text-ink">{entry.description || entry.action.replace(/_/g, ' ')}</p>
                        <p className="text-xs text-muted">
                          {entry.actor_name || entry.actor_id} ({entry.actor_type})
                          {entry.purpose ? ` · Purpose: ${entry.purpose}` : ''}
                        </p>
                      </div>
                      <span className="font-mono text-xs tabular-nums text-muted">{formatDateTimeIst(entry.occurred_at)}</span>
                    </div>
                  ))}
                </div>
              )
            )}
          </>
        )}
      </div>

      <ConfirmReasonModal
        open={overrideOpen}
        onClose={() => setOverrideOpen(false)}
        onConfirm={handleOverride}
        title="Proceed under emergency protocol"
        description="Care will not wait for insurer confirmation. Your name, timestamp, and reason are logged in the append-only audit trail."
        confirmLabel="Log emergency override"
        confirmVariant="danger"
        loading={overrideLoading}
        error={overrideError}
        reasonPresets={[
          'Life-saving stabilization required before verification completes',
          'Insurer agent unreachable during night-shift emergency',
          'Pending reviewer confirmation; acute trauma admission',
        ]}
      />
    </HospitalLayout>
  );
}
