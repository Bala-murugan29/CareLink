import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { setBearerTokenProvider, setExtraHeadersProvider } from '../api/client';
import { ENV } from '../config/env';
import type { PortalId, UserRole, UserSession } from '../types/domain';
import { generateUuid } from '../utils/format';
import { usePreferences } from './PreferencesContext';

export interface RolePreset {
  id: string;
  portal: PortalId;
  role: UserRole;
  label: string;
  portalLabel: string;
  organization: string;
  description: string;
  defaultRoute: string;
}

export const ROLE_PRESETS: RolePreset[] = [
  {
    id: 'hospital-clerk',
    portal: 'hospital',
    role: 'ADMISSION_CLERK',
    label: 'Admission Clerk',
    portalLabel: 'Hospital',
    organization: 'Hospital Desk (Review)',
    description: 'New verifications, policy card scan, consent capture, and live board.',
    defaultRoute: '/hospital/verify',
  },
  {
    id: 'hospital-billing',
    portal: 'hospital',
    role: 'BILLING_EXEC',
    label: 'Billing / TPA Executive',
    portalLabel: 'Hospital',
    organization: 'Hospital Billing (Review)',
    description: 'Pre-authorization, documents, escalations, overrides, and analytics.',
    defaultRoute: '/hospital',
  },
  {
    id: 'hospital-admin',
    portal: 'hospital',
    role: 'HOSPITAL_ADMIN',
    label: 'Hospital Admin',
    portalLabel: 'Hospital',
    organization: 'Hospital Administration (Review)',
    description: 'Escalation policy, on-call rosters, integrations, and audit trail.',
    defaultRoute: '/hospital/settings',
  },
  {
    id: 'hospital-auditor',
    portal: 'hospital',
    role: 'AUDITOR',
    label: 'Hospital Auditor',
    portalLabel: 'Hospital',
    organization: 'Compliance (Review)',
    description: 'Read-only access to cases and append-only audit logs.',
    defaultRoute: '/hospital/cases',
  },
  {
    id: 'insurer-claims',
    portal: 'insurer',
    role: 'CLAIMS_OFFICER',
    label: 'Claims Officer',
    portalLabel: 'Insurer',
    organization: 'Insurer Review Desk (Review)',
    description: 'Operations board, flagged review queue, rule trace, and decisions.',
    defaultRoute: '/insurer',
  },
  {
    id: 'insurer-risk',
    portal: 'insurer',
    role: 'RISK_ANALYST',
    label: 'Risk Analyst',
    portalLabel: 'Insurer',
    organization: 'Insurer Risk (Review)',
    description: 'Fraud and anomaly flags, requests log, and operations metrics.',
    defaultRoute: '/insurer/flags',
  },
  {
    id: 'insurer-admin',
    portal: 'insurer',
    role: 'INSURER_ADMIN',
    label: 'Insurer Admin',
    portalLabel: 'Insurer',
    organization: 'Insurer Administration (Review)',
    description: 'Rules editor, simulator, thresholds, hospital registry, and keys.',
    defaultRoute: '/insurer/rules',
  },
  {
    id: 'insurer-auditor',
    portal: 'insurer',
    role: 'AUDITOR',
    label: 'Insurer Auditor',
    portalLabel: 'Insurer',
    organization: 'Insurer Compliance (Review)',
    description: 'Searchable A2A message log and read-only audit records.',
    defaultRoute: '/insurer/audit',
  },
  {
    id: 'oncall-officer',
    portal: 'oncall',
    role: 'ONCALL_OFFICER',
    label: 'On-Call Officer',
    portalLabel: 'Mobile On-Call',
    organization: 'On-Call Rotation (Review)',
    description: 'Focused alert summary and one-tap decisions with PIN confirmation.',
    defaultRoute: '/oncall',
  },
  {
    id: 'patient-user',
    portal: 'patient',
    role: 'PATIENT',
    label: 'Patient / Family',
    portalLabel: 'Patient Portal',
    organization: 'Beneficiary Access',
    description: 'Plain-language consent, live verification status, and access history.',
    defaultRoute: '/patient',
  },
];

const SESSION_KEY = 'carelink_review_session_v1';
const PIN_KEY = 'carelink_desk_pin_hash_v1';

function encodePin(pin: string): string {
  // Non-cryptographic local obfuscation for shared-desk lock UX (real auth uses backend OIDC JWT)
  let h = 2166136261;
  for (let i = 0; i < pin.length; i += 1) {
    h ^= pin.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return `fnv1a:${(h >>> 0).toString(16)}`;
}

function loadSession(): UserSession | null {
  try {
    const raw = sessionStorage.getItem(SESSION_KEY) || localStorage.getItem(SESSION_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as UserSession;
    if (!parsed?.portal || !parsed?.role) return null;
    return parsed;
  } catch {
    return null;
  }
}

interface AuthContextValue {
  session: UserSession | null;
  isLocked: boolean;
  hasDeskPin: boolean;
  oidcConfigured: boolean;
  startOidcSignIn: () => { started: boolean; message?: string };
  enterReviewRole: (presetId: string) => RolePreset | null;
  signOut: () => void;
  lockDesk: () => void;
  unlockDesk: (pin?: string) => boolean;
  saveDeskPin: (pin: string) => void;
  hasRole: (allowed: UserRole[]) => boolean;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const { idleLockMinutes } = usePreferences();
  const [session, setSession] = useState<UserSession | null>(loadSession);
  const [isLocked, setIsLocked] = useState(false);
  const [hasDeskPin, setHasDeskPin] = useState(() => Boolean(localStorage.getItem(PIN_KEY)));
  const accessTokenRef = useRef<string | null>(null);

  const oidcConfigured = Boolean(ENV.oidcAuthorizeUrl && ENV.oidcClientId);

  useEffect(() => {
    setBearerTokenProvider(() => accessTokenRef.current);
  }, []);

  useEffect(() => {
    setExtraHeadersProvider((): Record<string, string> => {
      if (session?.mode !== 'review') return {};
      return {
        'X-Dev-Role': session.role,
        'X-Dev-Subject': session.subject,
      };
    });
    return () => setExtraHeadersProvider(() => ({}));
  }, [session]);

  // Capture standard OIDC implicit/PKCE redirect fragment or token handoff if returned by backend gateway
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const hash = window.location.hash;
    if (!hash || !hash.includes('access_token=')) return;
    const params = new URLSearchParams(hash.replace(/^#/, ''));
    const token = params.get('access_token');
    if (token) {
      accessTokenRef.current = token;
      const oidcSession: UserSession = {
        mode: 'oidc',
        subject: 'oidc-user',
        full_name: 'Authenticated Staff',
        portal: 'hospital',
        role: 'ADMISSION_CLERK',
        organization: 'OIDC Session',
      };
      setSession(oidcSession);
      try {
        sessionStorage.setItem(SESSION_KEY, JSON.stringify(oidcSession));
      } catch {
        // Ignore
      }
      window.history.replaceState(null, '', window.location.pathname + window.location.search);
    }
  }, []);

  // Idle auto-lock for shared hospital/insurer desks
  useEffect(() => {
    if (!session || session.portal === 'patient' || isLocked || idleLockMinutes <= 0) return;
    let timer = window.setTimeout(() => setIsLocked(true), idleLockMinutes * 60_000);
    const reset = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setIsLocked(true), idleLockMinutes * 60_000);
    };
    const events: Array<keyof WindowEventMap> = ['pointerdown', 'keydown', 'scroll'];
    events.forEach((ev) => window.addEventListener(ev, reset, { passive: true }));
    return () => {
      window.clearTimeout(timer);
      events.forEach((ev) => window.removeEventListener(ev, reset));
    };
  }, [session, isLocked, idleLockMinutes]);

  const startOidcSignIn = useCallback(() => {
    if (!oidcConfigured) {
      return {
        started: false,
        message: 'OIDC SSO is not configured yet. Set VITE_OIDC_AUTHORIZE_URL and VITE_OIDC_CLIENT_ID in your environment, or use a review role below.',
      };
    }
    const state = generateUuid();
    try {
      sessionStorage.setItem('carelink_oidc_state', state);
    } catch {
      // Ignore
    }
    const redirectUri = ENV.oidcRedirectUri || `${window.location.origin}/login`;
    const url = new URL(ENV.oidcAuthorizeUrl);
    url.searchParams.set('client_id', ENV.oidcClientId);
    url.searchParams.set('redirect_uri', redirectUri);
    url.searchParams.set('response_type', 'code');
    url.searchParams.set('scope', 'openid profile email');
    url.searchParams.set('state', state);
    window.location.assign(url.toString());
    return { started: true };
  }, [oidcConfigured]);

  const enterReviewRole = useCallback((presetId: string) => {
    const preset = ROLE_PRESETS.find((r) => r.id === presetId);
    if (!preset) return null;
    accessTokenRef.current = null;
    const next: UserSession = {
      mode: 'review',
      subject: `review:${preset.id}`,
      full_name: preset.label,
      portal: preset.portal,
      role: preset.role,
      organization: preset.organization,
    };
    setSession(next);
    setIsLocked(false);
    try {
      localStorage.setItem(SESSION_KEY, JSON.stringify(next));
    } catch {
      // Ignore
    }
    return preset;
  }, []);

  const signOut = useCallback(() => {
    accessTokenRef.current = null;
    setSession(null);
    setIsLocked(false);
    try {
      sessionStorage.removeItem(SESSION_KEY);
      localStorage.removeItem(SESSION_KEY);
    } catch {
      // Ignore
    }
  }, []);

  const lockDesk = useCallback(() => {
    if (session) setIsLocked(true);
  }, [session]);

  const saveDeskPin = useCallback((pin: string) => {
    if (pin.length < 4) return;
    try {
      localStorage.setItem(PIN_KEY, encodePin(pin));
      setHasDeskPin(true);
    } catch {
      // Ignore
    }
  }, []);

  const unlockDesk = useCallback((pin?: string) => {
    const stored = localStorage.getItem(PIN_KEY);
    if (!stored) {
      setIsLocked(false);
      return true;
    }
    if (pin && encodePin(pin) === stored) {
      setIsLocked(false);
      return true;
    }
    return false;
  }, []);

  const hasRole = useCallback(
    (allowed: UserRole[]) => {
      if (!session) return false;
      return allowed.includes(session.role);
    },
    [session],
  );

  const value = useMemo(
    () => ({
      session,
      isLocked,
      hasDeskPin,
      oidcConfigured,
      startOidcSignIn,
      enterReviewRole,
      signOut,
      lockDesk,
      unlockDesk,
      saveDeskPin,
      hasRole,
    }),
    [session, isLocked, hasDeskPin, oidcConfigured, startOidcSignIn, enterReviewRole, signOut, lockDesk, unlockDesk, saveDeskPin, hasRole],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth must be used within AuthProvider');
  return ctx;
}
