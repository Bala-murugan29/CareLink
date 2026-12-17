import {
  ArrowLeftRight,
  CheckCircle2,
  Clock,
  Globe,
  Moon,
  Printer,
  ShieldCheck,
  Sun,
  Type,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { useLocation, useNavigate, useParams } from 'react-router-dom';
import { ApiError } from '../../api/client';
import { hospitalApi } from '../../api/hospital';
import { BrandMark } from '../../components/BrandMark';
import {
  ApiErrorPanel,
  Button,
  ConfirmReasonModal,
  EmptyStatePanel,
  Field,
  Input,
  OfflineBanner,
  Skeleton,
  TabBar,
} from '../../components/ui/Primitives';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { useAsyncQuery, useOnlineStatus } from '../../hooks/useAsyncQuery';
import type { VerificationCase } from '../../types/domain';
import { formatDateTimeIst } from '../../utils/format';

type PatientTab = 'consent' | 'status' | 'access';

function derivePatientStep(vCase: VerificationCase): 1 | 2 | 3 {
  if (vCase.state === 'RESOLVED' || vCase.state === 'CLOSED' || vCase.state === 'PREAUTH_DECIDED' || vCase.outcome === 'ELIGIBLE') {
    return 3;
  }
  if (vCase.eligibility?.status === 'ACTIVE' || vCase.eligibility?.status === 'GRACE_PERIOD' || vCase.outcome === 'EMERGENCY_OVERRIDE') {
    return 2;
  }
  return 1;
}

export function PatientPortal() {
  const { caseId: routeCaseId } = useParams();
  const location = useLocation();
  const navigate = useNavigate();
  const { theme, toggleTheme, language, toggleLanguage, largeText, setLargeText, t } = usePreferences();
  const { pushToast } = useToast();
  const online = useOnlineStatus();

  const initialTab: PatientTab = location.pathname.includes('/status')
    ? 'status'
    : location.pathname.includes('/access')
      ? 'access'
      : 'consent';

  const [tab, setTab] = useState<PatientTab>(initialTab);
  const [caseInput, setCaseInput] = useState(routeCaseId || '');
  const [activeCaseId, setActiveCaseId] = useState(routeCaseId || '');

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    if (routeCaseId !== undefined) {
      setActiveCaseId(routeCaseId);
      setCaseInput(routeCaseId);
    }
  }, [routeCaseId]);
  const [otp, setOtp] = useState('');
  const [submittingConsent, setSubmittingConsent] = useState(false);
  const [consentOutcome, setConsentOutcome] = useState<'agreed' | 'declined' | null>(null);
  const [consentError, setConsentError] = useState<string | null>(null);
  const [revokeOpen, setRevokeOpen] = useState(false);
  const [revokeLoading, setRevokeLoading] = useState(false);

  const caseQuery = useAsyncQuery(
    (signal) => hospitalApi.getCase(activeCaseId, signal),
    [activeCaseId],
    { enabled: Boolean(activeCaseId) && tab === 'status' },
  );

  const accessQuery = useAsyncQuery(
    (signal) => hospitalApi.getPatientAccessHistory(activeCaseId, signal),
    [activeCaseId],
    { enabled: Boolean(activeCaseId) && tab === 'access' },
  );

  const handleLoadCase = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = caseInput.trim();
    if (!trimmed) return;
    setActiveCaseId(trimmed);
    setConsentOutcome(null);
    setConsentError(null);
    navigate(`/patient/${tab}/${encodeURIComponent(trimmed)}`, { replace: true });
  };

  const handleTabChange = (next: PatientTab) => {
    setTab(next);
    if (activeCaseId) {
      navigate(`/patient/${next}/${encodeURIComponent(activeCaseId)}`, { replace: true });
    } else {
      navigate(`/patient/${next}`, { replace: true });
    }
  };

  const submitConsent = async (granted: boolean) => {
    setConsentError(null);
    const id = activeCaseId || caseInput.trim();
    if (!id) {
      setConsentError('Enter the request reference ID from your SMS or admission slip first.');
      return;
    }
    if (granted && otp.length !== 6) {
      setConsentError('Please enter the 6-digit OTP sent to your mobile number.');
      return;
    }
    setSubmittingConsent(true);
    try {
      await hospitalApi.recordConsent(id, {
        purpose: 'INSURANCE_VERIFICATION',
        method: 'OTP',
        granted,
        otp_code: granted ? otp : undefined,
      });
      setActiveCaseId(id);
      setConsentOutcome(granted ? 'agreed' : 'declined');
      pushToast({
        tone: granted ? 'success' : 'info',
        title: granted ? 'Consent recorded' : 'Consent declined',
      });
    } catch (err) {
      setConsentError(err instanceof ApiError ? err.message : 'Could not record consent right now.');
    } finally {
      setSubmittingConsent(false);
    }
  };

  const handleRevoke = async (reason: string) => {
    if (!activeCaseId) return;
    setRevokeLoading(true);
    try {
      await hospitalApi.revokeConsent(activeCaseId, reason);
      setRevokeOpen(false);
      pushToast({ tone: 'success', title: 'Consent revoked' });
      accessQuery.refetch();
    } catch (err) {
      pushToast({ tone: 'danger', title: 'Could not revoke consent', detail: err instanceof ApiError ? err.message : undefined });
    } finally {
      setRevokeLoading(false);
    }
  };

  const currentStep = caseQuery.data ? derivePatientStep(caseQuery.data) : 1;

  return (
    <div className="flex min-h-screen flex-col bg-canvas text-ink">
      <header className="no-print sticky top-0 z-30 flex h-14 items-center justify-between gap-3 border-b border-line bg-surface/95 px-4 backdrop-blur-sm sm:px-6">
        <div className="flex items-center gap-2.5 whitespace-nowrap">
          <BrandMark className="h-6 w-6 text-ink" />
          <span className="font-display text-base font-semibold tracking-tight">CareLink</span>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={toggleLanguage}
            className="inline-flex min-h-[40px] items-center gap-1.5 rounded-md border border-line bg-canvas px-3 text-xs font-medium text-ink hover:bg-subtle"
          >
            <Globe className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{language === 'en' ? 'हिन्दी' : 'English'}</span>
          </button>
          <button
            type="button"
            onClick={() => setLargeText(!largeText)}
            aria-label="Toggle large text"
            aria-pressed={largeText}
            className={`flex h-10 w-10 items-center justify-center rounded-md border ${largeText ? 'border-primary bg-primary-soft text-primary' : 'border-line text-muted hover:bg-subtle hover:text-ink'}`}
          >
            <Type className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={toggleTheme}
            aria-label="Toggle dark mode"
            className="flex h-10 w-10 items-center justify-center rounded-md text-muted hover:bg-subtle hover:text-ink"
          >
            {theme === 'dark' ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </button>
          <button
            type="button"
            onClick={() => navigate('/login')}
            className="inline-flex min-h-[40px] items-center gap-1.5 rounded-md border border-line px-3 text-xs font-medium text-ink hover:bg-subtle"
          >
            <ArrowLeftRight className="h-3.5 w-3.5" aria-hidden="true" />
            <span className="hidden sm:inline">Portals</span>
          </button>
        </div>
      </header>

      {!online && <OfflineBanner />}

      <main className="mx-auto w-full max-w-4xl flex-1 space-y-6 px-4 py-8 sm:px-6">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
          <div>
            <h1 className="text-balance text-2xl font-semibold tracking-tight text-ink sm:text-3xl">{t('patient.title')}</h1>
            <p className="mt-1 text-base text-muted">{t('patient.subtitle')}</p>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => window.print()}
            className="no-print"
            icon={<Printer className="h-3.5 w-3.5" aria-hidden="true" />}
          >
            Print / kiosk copy
          </Button>
        </div>

        {/* Request ID lookup bar */}
        <form onSubmit={handleLoadCase} className="no-print flex flex-col gap-3 rounded-lg border border-line bg-surface p-4 sm:flex-row sm:items-end">
          <Field label="Request reference ID (from SMS, WhatsApp, or desk slip)" htmlFor="patient-ref" className="flex-1">
            <Input
              id="patient-ref"
              value={caseInput}
              onChange={(e) => setCaseInput(e.target.value)}
              placeholder="Enter reference ID…"
              className="font-mono"
            />
          </Field>
          <Button variant="primary" type="submit">Load request</Button>
        </form>

        <TabBar
          ariaLabel="Patient portal sections"
          value={tab}
          onChange={handleTabChange}
          tabs={[
            { value: 'consent', label: t('patient.tabConsent') },
            { value: 'status', label: t('patient.tabStatus') },
            { value: 'access', label: t('patient.tabAccess') },
          ]}
        />

        {tab === 'consent' && (
          consentOutcome ? (
            <section className={`space-y-4 rounded-lg border p-6 sm:p-8 ${consentOutcome === 'agreed' ? 'border-success-line bg-success-soft' : 'border-line bg-surface'}`}>
              <CheckCircle2 className={`h-8 w-8 ${consentOutcome === 'agreed' ? 'text-success' : 'text-muted'}`} aria-hidden="true" />
              <h2 className="text-xl font-semibold text-ink">
                {consentOutcome === 'agreed' ? 'Thank you. Your consent has been saved.' : 'You chose not to share your insurance details.'}
              </h2>
              <p className="text-base text-muted">
                {consentOutcome === 'agreed'
                  ? 'The hospital can now verify your insurance directly with your insurer.'
                  : 'No insurance check will be started. Please speak with the hospital admission desk for other options.'}
              </p>
              {consentOutcome === 'agreed' && (
                <Button variant="primary" size="lg" onClick={() => handleTabChange('status')}>
                  View verification status
                </Button>
              )}
            </section>
          ) : (
            <section className="divide-y divide-line rounded-lg border border-line bg-surface">
              <div className="space-y-2 p-6">
                <div className="flex items-center gap-2 text-primary">
                  <ShieldCheck className="h-5 w-5" aria-hidden="true" />
                  <h2 className="text-xl font-semibold text-ink">{t('patient.consentHeading')}</h2>
                </div>
                <p className="text-base leading-relaxed text-muted">{t('patient.consentBody')}</p>
              </div>

              <div className="grid divide-y divide-line sm:grid-cols-3 sm:divide-x sm:divide-y-0">
                <div className="space-y-1.5 p-5">
                  <h3 className="text-sm font-semibold text-ink">{t('patient.whatChecked')}</h3>
                  <p className="text-sm leading-relaxed text-muted">{t('patient.whatCheckedBody')}</p>
                </div>
                <div className="space-y-1.5 p-5">
                  <h3 className="text-sm font-semibold text-ink">{t('patient.whyChecked')}</h3>
                  <p className="text-sm leading-relaxed text-muted">{t('patient.whyCheckedBody')}</p>
                </div>
                <div className="space-y-1.5 p-5">
                  <h3 className="text-sm font-semibold text-ink">{t('patient.howLong')}</h3>
                  <p className="text-sm leading-relaxed text-muted">{t('patient.howLongBody')}</p>
                </div>
              </div>

              <div className="space-y-5 p-6">
                <Field label={t('patient.otpLabel')} htmlFor="patient-otp" className="max-w-xs">
                  <Input
                    id="patient-otp"
                    inputMode="numeric"
                    maxLength={6}
                    value={otp}
                    onChange={(e) => setOtp(e.target.value.replace(/\D/g, ''))}
                    placeholder="••••••"
                    className="font-mono text-lg tracking-widest"
                  />
                </Field>

                {consentError && <p role="alert" className="text-sm font-medium text-danger">{consentError}</p>}

                <div className="flex flex-wrap items-center gap-3">
                  <Button variant="primary" size="lg" loading={submittingConsent} onClick={() => void submitConsent(true)}>
                    {t('patient.agree')}
                  </Button>
                  <Button variant="secondary" size="lg" disabled={submittingConsent} onClick={() => void submitConsent(false)}>
                    {t('patient.disagree')}
                  </Button>
                </div>
              </div>
            </section>
          )
        )}

        {tab === 'status' && (
          !activeCaseId ? (
            <EmptyStatePanel
              title="Enter your request reference ID above"
              description="You can find the reference ID in the SMS or WhatsApp message sent by the hospital, or ask at the admission desk."
            />
          ) : caseQuery.status === 'loading' ? (
            <Skeleton className="h-44 rounded-lg" />
          ) : caseQuery.status === 'error' && caseQuery.error ? (
            <ApiErrorPanel error={caseQuery.error} onRetry={caseQuery.refetch} />
          ) : (
            <section className="space-y-6 rounded-lg border border-line bg-surface p-6">
              <div>
                <p className="font-mono text-xs text-muted">Reference: {activeCaseId}</p>
                <h2 className="mt-1 text-xl font-semibold text-ink">
                  {currentStep === 3
                    ? t('patient.stepReady')
                    : currentStep === 2
                      ? t('patient.stepApproved')
                      : t('patient.stepChecking')}
                </h2>
              </div>

              <ol className="grid gap-4 border-t border-line pt-5 sm:grid-cols-3">
                {[
                  { step: 1, label: t('patient.stepChecking') },
                  { step: 2, label: t('patient.stepApproved') },
                  { step: 3, label: t('patient.stepReady') },
                ].map((s) => {
                  const done = currentStep > s.step;
                  const active = currentStep === s.step;
                  return (
                    <li
                      key={s.step}
                      className={`flex items-center gap-3 rounded-md border p-4 ${
                        done
                          ? 'border-success-line bg-success-soft text-success'
                          : active
                            ? 'border-info-line bg-info-soft text-info'
                            : 'border-line bg-canvas text-muted'
                      }`}
                    >
                      {done ? <CheckCircle2 className="h-5 w-5 shrink-0" /> : <Clock className="h-5 w-5 shrink-0" />}
                      <span className="text-sm font-semibold">{s.label}</span>
                    </li>
                  );
                })}
              </ol>

              <p className="text-xs text-muted">
                Only basic verification progress is shown here to protect your privacy.
              </p>
            </section>
          )
        )}

        {tab === 'access' && (
          !activeCaseId ? (
            <EmptyStatePanel
              title="Enter your request reference ID above"
              description="Once loaded, you can see who accessed your insurance details and revoke active consent where permitted."
            />
          ) : accessQuery.status === 'loading' ? (
            <Skeleton className="h-44 rounded-lg" />
          ) : accessQuery.status === 'error' && accessQuery.error ? (
            <ApiErrorPanel error={accessQuery.error} onRetry={accessQuery.refetch} />
          ) : (
            <div className="space-y-4">
              <div className="flex justify-end">
                <Button variant="danger" size="sm" onClick={() => setRevokeOpen(true)}>
                  {t('patient.revokeConsent')}
                </Button>
              </div>
              {!accessQuery.data || accessQuery.data.length === 0 ? (
                <EmptyStatePanel title="No access records found yet" description="Every view or agent exchange of your insurance data is logged here." />
              ) : (
                <div className="divide-y divide-line rounded-lg border border-line bg-surface">
                  {accessQuery.data.map((entry) => (
                    <div key={entry.id} className="flex flex-col gap-1 px-5 py-4 sm:flex-row sm:items-center sm:justify-between">
                      <div>
                        <p className="text-sm font-semibold text-ink">{entry.organization} · {entry.actor_role}</p>
                        <p className="text-xs text-muted">{entry.purpose}</p>
                      </div>
                      <span className="font-mono text-xs tabular-nums text-muted">{formatDateTimeIst(entry.accessed_at)}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )
        )}
      </main>

      <ConfirmReasonModal
        open={revokeOpen}
        onClose={() => setRevokeOpen(false)}
        onConfirm={handleRevoke}
        title="Revoke insurance data consent"
        description="The hospital and insurer will stop any new checks using this consent. Previously completed checks may be retained for legal audit requirements."
        confirmLabel="Revoke consent"
        confirmVariant="danger"
        reasonLabel="Reason (optional note)"
        minLength={2}
        loading={revokeLoading}
      />
    </div>
  );
}
