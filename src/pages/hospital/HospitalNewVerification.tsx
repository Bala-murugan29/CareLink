import { Camera, CheckCircle2, FileUp, Loader2, Mic, RotateCcw, ShieldCheck } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { z } from 'zod';
import { ApiError } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import {
  Button,
  Field,
  Input,
  PageIntro,
  SegmentedControl,
  Select,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useOfflineCaseQueue, useOnlineStatus } from '../../hooks/useAsyncQuery';
import type { ConsentMethod, CreateCaseRequest, ServiceCategory, Urgency } from '../../types/domain';
import { generateUuid } from '../../utils/format';
import { HospitalLayout } from './HospitalLayout';

const DRAFT_KEY = 'carelink_new_verification_draft_v1';

interface DraftState {
  urgency: Urgency;
  service_category: ServiceCategory;
  admission_datetime: string;
  insurer_id: string;
  policy_number: string;
  member_id: string;
  national_health_id: string;
  patient_name: string;
  date_of_birth: string;
  phone: string;
  consent_method: ConsentMethod;
  consent_captured: boolean;
  otp_code: string;
  verbal_note: string;
}

function defaultAdmissionLocal(): string {
  const now = new Date();
  const offsetMs = now.getTimezoneOffset() * 60_000;
  return new Date(now.getTime() - offsetMs).toISOString().slice(0, 16);
}

function emptyDraft(): DraftState {
  return {
    urgency: 'EMERGENCY',
    service_category: 'INPATIENT',
    admission_datetime: defaultAdmissionLocal(),
    insurer_id: '',
    policy_number: '',
    member_id: '',
    national_health_id: '',
    patient_name: '',
    date_of_birth: '',
    phone: '',
    consent_method: 'OTP',
    consent_captured: false,
    otp_code: '',
    verbal_note: '',
  };
}

function loadDraft(): DraftState {
  try {
    const raw = localStorage.getItem(DRAFT_KEY);
    if (!raw) return emptyDraft();
    return { ...emptyDraft(), ...(JSON.parse(raw) as Partial<DraftState>) };
  } catch {
    return emptyDraft();
  }
}

const formSchema = z
  .object({
    insurer_id: z.string().trim().min(1, 'Select or enter an insurer ID.'),
    policy_number: z.string().trim(),
    member_id: z.string().trim(),
    national_health_id: z.string().trim(),
    patient_name: z.string().trim().min(2, 'Enter the patient full name.'),
    date_of_birth: z.string().regex(/^\d{4}-\d{2}-\d{2}$/, 'Enter a valid date of birth.'),
    phone: z
      .string()
      .trim()
      .refine((v) => v === '' || v.replace(/\D/g, '').length >= 10, 'Phone number should have at least 10 digits.'),
    admission_datetime: z.string().min(1, 'Select admission date and time.'),
    consent_method: z.enum(['OTP', 'ESIGN', 'VERBAL_RECORDED', 'EMERGENCY_IMPLIED']),
    consent_captured: z.boolean(),
    otp_code: z.string().trim(),
  })
  .superRefine((val, ctx) => {
    if (!val.policy_number && !val.member_id && !val.national_health_id) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ['policy_number'],
        message: 'Provide at least a policy number, member ID, or ABHA ID.',
      });
    }
    if (val.policy_number && val.policy_number.length < 6) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ['policy_number'],
        message: 'Policy number should have at least 6 characters.',
      });
    }
    if (!val.consent_captured) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ['consent_captured'],
        message: 'Capture or confirm patient consent before verifying.',
      });
    }
    if (val.consent_method === 'OTP' && val.otp_code && val.otp_code.length !== 6) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ['otp_code'],
        message: 'OTP should be 6 digits.',
      });
    }
  });

export function HospitalNewVerification() {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const navigate = useNavigate();
  const online = useOnlineStatus();
  const { enqueue } = useOfflineCaseQueue();
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [form, setForm] = useState<DraftState>(loadDraft);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [lowConfidence, setLowConfidence] = useState<Record<string, number>>({});
  const [scanning, setScanning] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<ApiError | null>(null);
  const [otpRequested, setOtpRequested] = useState(false);
  const [recordingVerbal, setRecordingVerbal] = useState(false);

  const insurersQuery = useAsyncQuery((signal) => hospitalApi.listInsurers(signal), []);
  const insurers = insurersQuery.data ?? [];

  useEffect(() => {
    try {
      localStorage.setItem(DRAFT_KEY, JSON.stringify(form));
    } catch {
      // Ignore storage errors
    }
  }, [form]);

  const update = <K extends keyof DraftState>(key: K, value: DraftState[K]) => {
    setForm((prev) => ({ ...prev, [key]: value }));
    setErrors((prev) => {
      if (!prev[key]) return prev;
      const copy = { ...prev };
      delete copy[key];
      return copy;
    });
  };

  const handleScanFile = async (file: File | undefined) => {
    if (!file) return;
    setScanning(true);
    setScanError(null);
    setLowConfidence({});
    try {
      const extracted = await hospitalApi.scanPolicyCard(file);
      setForm((prev) => ({
        ...prev,
        insurer_id: extracted.insurer_id || prev.insurer_id,
        policy_number: extracted.policy_number || prev.policy_number,
        member_id: extracted.member_id || prev.member_id,
        national_health_id: extracted.national_health_id || prev.national_health_id,
        patient_name: extracted.patient_name || prev.patient_name,
        date_of_birth: extracted.date_of_birth || prev.date_of_birth,
      }));
      const flagged: Record<string, number> = {};
      if (extracted.confidence) {
        Object.entries(extracted.confidence).forEach(([k, score]) => {
          if (score < 0.85) flagged[k] = score;
        });
      }
      setLowConfidence(flagged);
      pushToast({
        tone: 'success',
        title: 'Policy card extracted',
        detail:
          Object.keys(flagged).length > 0
            ? 'Review the highlighted fields before submitting.'
            : 'Confirm extracted fields and click Verify now.',
      });
    } catch (err) {
      const msg = err instanceof ApiError ? `${err.message} (${err.endpoint})` : 'Could not scan policy card.';
      setScanError(msg);
    } finally {
      setScanning(false);
      if (fileInputRef.current) fileInputRef.current.value = '';
    }
  };

  const handleReset = () => {
    const fresh = emptyDraft();
    setForm(fresh);
    setErrors({});
    setLowConfidence({});
    setSubmitError(null);
    setScanError(null);
    try {
      localStorage.removeItem(DRAFT_KEY);
    } catch {
      // Ignore
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSubmitError(null);
    const parsed = formSchema.safeParse(form);
    if (!parsed.success) {
      const nextErrors: Record<string, string> = {};
      parsed.error.issues.forEach((issue) => {
        const key = String(issue.path[0] || 'form');
        if (!nextErrors[key]) nextErrors[key] = issue.message;
      });
      setErrors(nextErrors);
      return;
    }

    const payload: CreateCaseRequest = {
      patient: {
        full_name: form.patient_name.trim(),
        date_of_birth: form.date_of_birth,
        phone: form.phone.trim() || undefined,
        national_health_id: form.national_health_id.trim() || undefined,
      },
      insurance: {
        insurer_id: form.insurer_id.trim(),
        policy_number: form.policy_number.trim(),
        member_id: form.member_id.trim() || null,
      },
      urgency: form.urgency,
      service_category: form.service_category,
      admission_datetime: new Date(form.admission_datetime).toISOString(),
      consent: {
        method: form.consent_method,
        captured: form.consent_captured,
        otp_code: form.consent_method === 'OTP' && form.otp_code ? form.otp_code : undefined,
        note: form.verbal_note.trim() || undefined,
      },
    };

    const idempotencyKey = generateUuid();

    if (!online) {
      enqueue({ idempotency_key: idempotencyKey, queued_at: new Date().toISOString(), payload });
      handleReset();
      pushToast({
        tone: 'warning',
        title: 'Saved offline for automatic retry',
        detail: 'Submit from the Live board once connectivity returns.',
      });
      navigate('/hospital');
      return;
    }

    setSubmitting(true);
    try {
      const res = await hospitalApi.createCase(payload, idempotencyKey);
      handleReset();
      pushToast({ tone: 'info', title: 'Verification started', detail: `Case ${res.case_id.slice(0, 8)} sent to insurer agent.` });
      navigate(`/hospital/cases/${encodeURIComponent(res.case_id)}`);
    } catch (err) {
      const apiErr =
        err instanceof ApiError
          ? err
          : new ApiError({ code: 'UNKNOWN', status: 0, requestId: 'local', endpoint: 'POST /cases' });
      setSubmitError(apiErr);
      if (apiErr.code === 'NETWORK_ERROR' || apiErr.code === 'ENDPOINT_NOT_CONFIGURED' || apiErr.code === 'UPSTREAM_UNAVAILABLE') {
        enqueue({
          idempotency_key: idempotencyKey,
          queued_at: new Date().toISOString(),
          payload,
          last_error: apiErr.message,
        });
      }
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <HospitalLayout breadcrumbs={[{ label: t('nav.newVerification') }]} hidePrimaryAction>
      <div className="mx-auto max-w-3xl space-y-6">
        <PageIntro
          title={t('verify.title')}
          description={t('verify.subtitle')}
          actions={
            <span className="inline-flex items-center gap-1.5 text-xs text-muted">
              <CheckCircle2 className="h-3.5 w-3.5 text-success" aria-hidden="true" />
              {t('verify.draftSaved')}
            </span>
          }
        />

        <form onSubmit={handleSubmit} noValidate className="divide-y divide-line rounded-lg border border-line bg-surface">
          {/* Step 1: Urgency & Card scan */}
          <div className="flex flex-col gap-5 p-6 sm:flex-row sm:items-end sm:justify-between">
            <div className="space-y-2">
              <span className="block text-sm font-medium text-ink">{t('verify.urgency')}</span>
              <SegmentedControl
                ariaLabel={t('verify.urgency')}
                value={form.urgency}
                onChange={(v) => update('urgency', v)}
                options={[
                  { value: 'EMERGENCY', label: t('verify.emergency') },
                  { value: 'URGENT', label: t('verify.urgent') },
                  { value: 'PLANNED', label: t('verify.planned') },
                ]}
              />
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <input
                ref={fileInputRef}
                type="file"
                accept="image/*,application/pdf"
                capture="environment"
                className="sr-only"
                onChange={(e) => void handleScanFile(e.target.files?.[0])}
              />
              <Button
                variant="secondary"
                onClick={() => fileInputRef.current?.click()}
                loading={scanning}
                icon={scanning ? <Loader2 className="h-4 w-4 animate-spin" /> : <Camera className="h-4 w-4" aria-hidden="true" />}
              >
                {t('verify.scanCard')}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  if (fileInputRef.current) {
                    fileInputRef.current.removeAttribute('capture');
                    fileInputRef.current.click();
                  }
                }}
                icon={<FileUp className="h-4 w-4" aria-hidden="true" />}
              >
                Upload file
              </Button>
            </div>
          </div>

          {scanError && (
            <div role="alert" className="bg-danger-soft/50 px-6 py-3 text-xs text-danger">
              {scanError} You can continue entering details manually below.
            </div>
          )}

          {/* Step 2: Policy & Insurer */}
          <div className="grid gap-5 p-6 sm:grid-cols-2">
            <Field
              label={t('verify.insurer')}
              htmlFor="insurer_id"
              required
              error={errors.insurer_id}
              warning={lowConfidence.insurer_id !== undefined ? 'Low OCR confidence — please confirm.' : undefined}
              hint={insurers.length === 0 ? 'Enter an insurer ID while GET /insurers is unconnected.' : undefined}
            >
              {insurers.length > 0 ? (
                <Select
                  id="insurer_id"
                  value={form.insurer_id}
                  onChange={(e) => update('insurer_id', e.target.value)}
                  invalid={Boolean(errors.insurer_id)}
                >
                  <option value="">Select insurer…</option>
                  {insurers.map((ins) => (
                    <option key={ins.id} value={ins.id}>
                      {ins.name} ({ins.health_status})
                    </option>
                  ))}
                </Select>
              ) : (
                <Input
                  id="insurer_id"
                  value={form.insurer_id}
                  onChange={(e) => update('insurer_id', e.target.value)}
                  placeholder="e.g. ins_001"
                  invalid={Boolean(errors.insurer_id)}
                />
              )}
            </Field>

            <Field
              label={t('verify.policyNumber')}
              htmlFor="policy_number"
              required={!form.member_id && !form.national_health_id}
              error={errors.policy_number}
              warning={lowConfidence.policy_number !== undefined ? 'Low OCR confidence — please confirm.' : undefined}
            >
              <Input
                id="policy_number"
                value={form.policy_number}
                onChange={(e) => update('policy_number', e.target.value.toUpperCase())}
                placeholder="Enter policy number"
                className="font-mono"
                invalid={Boolean(errors.policy_number)}
                highlightWarning={lowConfidence.policy_number !== undefined}
              />
            </Field>

            <Field
              label={t('verify.memberId')}
              htmlFor="member_id"
              warning={lowConfidence.member_id !== undefined ? 'Low OCR confidence — please confirm.' : undefined}
            >
              <Input
                id="member_id"
                value={form.member_id}
                onChange={(e) => update('member_id', e.target.value)}
                placeholder="Optional member ID"
                className="font-mono"
                highlightWarning={lowConfidence.member_id !== undefined}
              />
            </Field>

            <Field
              label={t('verify.abha')}
              htmlFor="national_health_id"
              warning={lowConfidence.national_health_id !== undefined ? 'Low OCR confidence — please confirm.' : undefined}
            >
              <Input
                id="national_health_id"
                value={form.national_health_id}
                onChange={(e) => update('national_health_id', e.target.value)}
                placeholder="XX-XXXX-XXXX-XXXX"
                className="font-mono"
                highlightWarning={lowConfidence.national_health_id !== undefined}
              />
            </Field>
          </div>

          {/* Step 3: Patient & Admission */}
          <div className="grid gap-5 p-6 sm:grid-cols-2">
            <Field
              label={t('verify.patientName')}
              htmlFor="patient_name"
              required
              error={errors.patient_name}
              warning={lowConfidence.patient_name !== undefined ? 'Low OCR confidence — please confirm.' : undefined}
            >
              <Input
                id="patient_name"
                value={form.patient_name}
                onChange={(e) => update('patient_name', e.target.value)}
                placeholder="Name as on policy card"
                invalid={Boolean(errors.patient_name)}
                highlightWarning={lowConfidence.patient_name !== undefined}
              />
            </Field>

            <Field
              label={t('verify.dob')}
              htmlFor="date_of_birth"
              required
              error={errors.date_of_birth}
              warning={lowConfidence.date_of_birth !== undefined ? 'Low OCR confidence — please confirm.' : undefined}
            >
              <Input
                id="date_of_birth"
                type="date"
                value={form.date_of_birth}
                onChange={(e) => update('date_of_birth', e.target.value)}
                invalid={Boolean(errors.date_of_birth)}
                highlightWarning={lowConfidence.date_of_birth !== undefined}
              />
            </Field>

            <Field label={t('verify.phone')} htmlFor="phone" error={errors.phone}>
              <Input
                id="phone"
                type="tel"
                value={form.phone}
                onChange={(e) => update('phone', e.target.value)}
                placeholder="+91"
                className="font-mono"
                invalid={Boolean(errors.phone)}
              />
            </Field>

            <Field label={t('verify.serviceCategory')} htmlFor="service_category">
              <Select
                id="service_category"
                value={form.service_category}
                onChange={(e) => update('service_category', e.target.value as ServiceCategory)}
              >
                <option value="INPATIENT">Inpatient</option>
                <option value="ICU">ICU</option>
                <option value="EMERGENCY">Emergency</option>
                <option value="DAYCARE">Daycare</option>
                <option value="OUTPATIENT">Outpatient</option>
                <option value="MATERNITY">Maternity</option>
              </Select>
            </Field>

            <Field
              label={t('verify.admissionTime')}
              htmlFor="admission_datetime"
              required
              error={errors.admission_datetime}
              className="sm:col-span-2 sm:max-w-xs"
            >
              <Input
                id="admission_datetime"
                type="datetime-local"
                value={form.admission_datetime}
                onChange={(e) => update('admission_datetime', e.target.value)}
                invalid={Boolean(errors.admission_datetime)}
              />
            </Field>
          </div>

          {/* Step 4: Consent */}
          <div className="space-y-4 p-6">
            <div>
              <h2 className="text-sm font-semibold text-ink">{t('verify.consent')}</h2>
              <p className="mt-0.5 text-xs text-muted">
                Required under DPDP rules before sending patient identifiers to the insurer agent.
              </p>
            </div>

            <SegmentedControl
              ariaLabel="Consent method"
              value={form.consent_method}
              onChange={(m) => {
                update('consent_method', m);
                update('consent_captured', m === 'EMERGENCY_IMPLIED' && form.urgency === 'EMERGENCY');
              }}
              options={[
                { value: 'OTP', label: t('verify.sendOtp') },
                { value: 'VERBAL_RECORDED', label: t('verify.verbalConsent') },
                ...(form.urgency === 'EMERGENCY'
                  ? [{ value: 'EMERGENCY_IMPLIED' as ConsentMethod, label: t('verify.emergencyImplied') }]
                  : []),
              ]}
            />

            {form.consent_method === 'OTP' && (
              <div className="grid gap-4 sm:grid-cols-2">
                <div className="flex items-end gap-2">
                  <Button
                    variant="secondary"
                    onClick={() => {
                      setOtpRequested(true);
                      pushToast({
                        tone: 'info',
                        title: 'OTP dispatch queued with case creation',
                        detail: 'Once the backend OTP gateway is connected, the patient receives an SMS/WhatsApp code.',
                      });
                    }}
                  >
                    Send OTP to patient
                  </Button>
                  {otpRequested && <span className="pb-2 text-xs text-muted">Awaiting code</span>}
                </div>
                <Field label="6-digit OTP (if already received)" htmlFor="otp_code" error={errors.otp_code}>
                  <Input
                    id="otp_code"
                    inputMode="numeric"
                    maxLength={6}
                    value={form.otp_code}
                    onChange={(e) => {
                      const val = e.target.value.replace(/\D/g, '');
                      update('otp_code', val);
                      if (val.length === 6) update('consent_captured', true);
                    }}
                    placeholder="••••••"
                    className="font-mono"
                    invalid={Boolean(errors.otp_code)}
                  />
                </Field>
              </div>
            )}

            {form.consent_method === 'VERBAL_RECORDED' && (
              <div className="flex flex-wrap items-center gap-3">
                <Button
                  variant={recordingVerbal ? 'danger' : 'secondary'}
                  onClick={() => {
                    const next = !recordingVerbal;
                    setRecordingVerbal(next);
                    if (!next) update('consent_captured', true);
                  }}
                  icon={<Mic className="h-4 w-4" aria-hidden="true" />}
                >
                  {recordingVerbal ? 'Stop recording' : 'Mark verbal consent recorded'}
                </Button>
                <span className="text-xs text-muted">
                  Read standard disclosure aloud and store audio artifact when backend voice integration is connected.
                </span>
              </div>
            )}

            <label className="flex cursor-pointer items-start gap-2.5 text-sm text-ink">
              <input
                type="checkbox"
                checked={form.consent_captured}
                onChange={(e) => update('consent_captured', e.target.checked)}
                className="mt-1 h-4 w-4 rounded border-line-strong text-primary focus:ring-primary"
              />
              <span>
                I confirm patient or authorized family consent has been captured for insurance eligibility verification.
              </span>
            </label>
            {errors.consent_captured && (
              <p role="alert" className="text-xs font-medium text-danger">
                {errors.consent_captured}
              </p>
            )}
          </div>

          {submitError && (
            <div role="alert" className="bg-danger-soft/50 px-6 py-4 text-sm text-danger">
              <p className="font-semibold">Could not submit right now</p>
              <p className="mt-0.5 text-xs text-ink">
                {submitError.message} Reference ID: <span className="font-mono">{submitError.requestId.slice(0, 13)}</span>.
                {(submitError.code === 'NETWORK_ERROR' ||
                  submitError.code === 'ENDPOINT_NOT_CONFIGURED' ||
                  submitError.code === 'UPSTREAM_UNAVAILABLE') &&
                  ' A copy with its Idempotency-Key has been added to your local retry queue on the Live board.'}
              </p>
            </div>
          )}

          {/* Footer: single primary CTA */}
          <div className="flex flex-wrap items-center justify-between gap-3 p-6">
            <Button variant="ghost" onClick={handleReset} icon={<RotateCcw className="h-4 w-4" aria-hidden="true" />}>
              Clear form
            </Button>
            <Button
              variant="primary"
              size="lg"
              type="submit"
              loading={submitting}
              icon={<ShieldCheck className="h-4 w-4" aria-hidden="true" />}
            >
              {t('verify.submit')}
            </Button>
          </div>
        </form>
      </div>
    </HospitalLayout>
  );
}
