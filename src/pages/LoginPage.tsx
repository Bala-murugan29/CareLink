import { ArrowRight, Globe, KeyRound, Moon, ShieldCheck, Sun } from 'lucide-react';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { BrandMark } from '../components/BrandMark';
import { Button } from '../components/ui/Primitives';
import { ENV } from '../config/env';
import { ROLE_PRESETS, useAuth } from '../context/AuthContext';
import { usePreferences } from '../context/PreferencesContext';
import type { PortalId } from '../types/domain';

const PORTAL_META: Array<{ id: PortalId; title: string; subtitle: string }> = [
  { id: 'hospital', title: 'Hospital app', subtitle: 'Front desk admission, billing/TPA, admin, and audit' },
  { id: 'insurer', title: 'Insurer app', subtitle: 'Operations board, review desk, rules, risk, and network' },
  { id: 'oncall', title: 'Mobile on-call', subtitle: 'Single-scroll escalation alerts and one-tap decisions' },
  { id: 'patient', title: 'Patient portal', subtitle: 'Plain-language consent, live status, and access history' },
];

export function LoginPage() {
  const { startOidcSignIn, enterReviewRole, oidcConfigured } = useAuth();
  const { theme, toggleTheme, language, toggleLanguage } = usePreferences();
  const navigate = useNavigate();
  const [ssoNotice, setSsoNotice] = useState<string | null>(null);
  const [selectedPortal, setSelectedPortal] = useState<PortalId>('hospital');

  const handleSso = () => {
    const res = startOidcSignIn();
    if (!res.started && res.message) {
      setSsoNotice(res.message);
    }
  };

  const handleEnterRole = (presetId: string) => {
    const preset = enterReviewRole(presetId);
    if (preset) navigate(preset.defaultRoute);
  };

  const visibleRoles = ROLE_PRESETS.filter((r) => r.portal === selectedPortal);

  return (
    <div className="flex min-h-screen flex-col bg-canvas text-ink">
      <header className="mx-auto flex h-16 w-full max-w-6xl items-center justify-between gap-6 px-6">
        <div className="flex items-center gap-2.5 whitespace-nowrap">
          <BrandMark className="h-6 w-6 text-ink" />
          <span className="font-display text-base font-semibold tracking-tight">CareLink Agents</span>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={toggleLanguage}
            className="inline-flex min-h-[38px] items-center gap-1.5 rounded-md border border-line bg-surface px-3 text-xs font-medium text-ink transition-colors hover:bg-subtle focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            <Globe className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{language === 'en' ? 'हिन्दी' : 'English'}</span>
          </button>
          <button
            type="button"
            onClick={toggleTheme}
            className="inline-flex min-h-[38px] items-center gap-1.5 rounded-md border border-line bg-surface px-3 text-xs font-medium text-ink transition-colors hover:bg-subtle focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            {theme === 'dark' ? <Sun className="h-3.5 w-3.5" aria-hidden="true" /> : <Moon className="h-3.5 w-3.5" aria-hidden="true" />}
            <span>{theme === 'dark' ? 'Light mode' : 'Night shift'}</span>
          </button>
        </div>
      </header>

      <main className="mx-auto grid w-full max-w-6xl flex-1 items-center gap-10 px-6 py-10 lg:grid-cols-12 lg:gap-14">
        {/* Left: Calm institutional OIDC sign-in */}
        <section className="space-y-6 lg:col-span-5">
          <div className="space-y-3">
            <h1 className="text-balance text-3xl font-semibold leading-tight tracking-tight text-ink sm:text-4xl">
              Autonomous hospital–insurance verification.
            </h1>
            <p className="text-base leading-relaxed text-muted">
              Fast, calm answers at the admission desk. Humans step in only when an exception needs judgment, and care is never blocked.
            </p>
          </div>

          <div className="rounded-lg border border-line bg-surface p-6">
            <h2 className="text-base font-semibold text-ink">Staff sign in</h2>
            <p className="mt-1 text-sm text-muted">
              Authenticate with your organization’s identity provider (OIDC / SSO).
            </p>

            <div className="mt-5">
              <Button
                variant="primary"
                size="lg"
                onClick={handleSso}
                className="w-full"
                icon={<KeyRound className="h-4 w-4" aria-hidden="true" />}
              >
                Sign in with SSO (OIDC)
              </Button>
            </div>

            {ssoNotice && (
              <p role="status" className="mt-3 text-xs leading-relaxed text-warning">
                {ssoNotice}
              </p>
            )}

            <dl className="mt-5 space-y-1.5 border-t border-line pt-4 text-xs text-muted">
              <div className="flex items-center justify-between gap-2">
                <dt>Hospital API</dt>
                <dd className="truncate font-mono text-ink">{ENV.hospitalApiBaseUrl}</dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt>Insurer API</dt>
                <dd className="truncate font-mono text-ink">{ENV.insurerApiBaseUrl}</dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt>OIDC provider</dt>
                <dd className="truncate font-mono text-ink">{oidcConfigured ? 'Configured' : 'Awaiting env setup'}</dd>
              </div>
            </dl>
          </div>

          <div className="flex items-start gap-2.5 text-xs text-muted">
            <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-success" aria-hidden="true" />
            <span>
              Frontend-only handoff build. All screens send live requests to the configured endpoints with no sample records.
            </span>
          </div>
        </section>

        {/* Right: Review Access Role Switcher across all 4 portals */}
        <section className="rounded-lg border border-line bg-surface lg:col-span-7">
          <div className="border-b border-line px-6 py-5">
            <h2 className="text-base font-semibold text-ink">Review access by portal and role</h2>
            <p className="mt-1 text-sm text-muted">
              Select a workspace below to inspect role-scoped screens prior to connecting your OIDC server.
            </p>
          </div>

          <div className="grid sm:grid-cols-12">
            <div role="tablist" aria-label="Portals" className="border-b border-line sm:col-span-5 sm:border-r sm:border-b-0">
              {PORTAL_META.map((portal) => {
                const active = selectedPortal === portal.id;
                return (
                  <button
                    key={portal.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    onClick={() => setSelectedPortal(portal.id)}
                    className={`flex w-full flex-col items-start gap-0.5 border-b border-line px-5 py-4 text-left transition-colors last:border-b-0 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-primary ${
                      active ? 'bg-primary-soft text-primary' : 'text-ink hover:bg-subtle'
                    }`}
                  >
                    <span className="text-sm font-semibold">{portal.title}</span>
                    <span className={`text-xs ${active ? 'text-primary/85' : 'text-muted'}`}>{portal.subtitle}</span>
                  </button>
                );
              })}
            </div>

            <div className="divide-y divide-line sm:col-span-7">
              {visibleRoles.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  onClick={() => handleEnterRole(preset.id)}
                  className="group flex w-full items-center justify-between gap-4 px-5 py-4 text-left transition-colors hover:bg-subtle focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-primary"
                >
                  <div className="min-w-0">
                    <p className="text-sm font-semibold text-ink">{preset.label}</p>
                    <p className="mt-0.5 text-xs text-muted">{preset.description}</p>
                    <p className="mt-1 font-mono text-[11px] text-muted">{preset.role}</p>
                  </div>
                  <ArrowRight className="h-4 w-4 shrink-0 text-muted transition-transform group-hover:translate-x-0.5 group-hover:text-primary" aria-hidden="true" />
                </button>
              ))}
            </div>
          </div>
        </section>
      </main>
    </div>
  );
}
