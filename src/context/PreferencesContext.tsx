import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import { TRANSLATIONS, type Language } from '../i18n/translations';

export type ThemeMode = 'light' | 'dark';

interface StoredPrefs {
  theme: ThemeMode;
  language: Language;
  largeText: boolean;
  highContrast: boolean;
  idleLockMinutes: number;
}

const STORAGE_KEY = 'carelink_preferences_v1';

const DEFAULT_PREFS: StoredPrefs = {
  theme: 'light',
  language: 'en',
  largeText: false,
  highContrast: false,
  idleLockMinutes: 15,
};

function loadPrefs(): StoredPrefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_PREFS;
    const parsed = JSON.parse(raw) as Partial<StoredPrefs>;
    return {
      theme: parsed.theme === 'dark' ? 'dark' : 'light',
      language: parsed.language === 'hi' ? 'hi' : 'en',
      largeText: Boolean(parsed.largeText),
      highContrast: Boolean(parsed.highContrast),
      idleLockMinutes: typeof parsed.idleLockMinutes === 'number' && parsed.idleLockMinutes >= 0 ? parsed.idleLockMinutes : 15,
    };
  } catch {
    return DEFAULT_PREFS;
  }
}

interface PreferencesContextValue extends StoredPrefs {
  setTheme: (theme: ThemeMode) => void;
  toggleTheme: () => void;
  setLanguage: (lang: Language) => void;
  toggleLanguage: () => void;
  setLargeText: (v: boolean) => void;
  setHighContrast: (v: boolean) => void;
  setIdleLockMinutes: (mins: number) => void;
  t: (key: string) => string;
}

const PreferencesContext = createContext<PreferencesContextValue | null>(null);

export function PreferencesProvider({ children }: { children: ReactNode }) {
  const [prefs, setPrefs] = useState<StoredPrefs>(loadPrefs);

  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle('dark', prefs.theme === 'dark');
    root.classList.toggle('large-text', prefs.largeText);
    root.classList.toggle('high-contrast', prefs.highContrast);
    root.lang = prefs.language;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
    } catch {
      // Ignore storage errors
    }
  }, [prefs]);

  const setTheme = useCallback((theme: ThemeMode) => setPrefs((p) => ({ ...p, theme })), []);
  const toggleTheme = useCallback(() => setPrefs((p) => ({ ...p, theme: p.theme === 'dark' ? 'light' : 'dark' })), []);
  const setLanguage = useCallback((language: Language) => setPrefs((p) => ({ ...p, language })), []);
  const toggleLanguage = useCallback(() => setPrefs((p) => ({ ...p, language: p.language === 'en' ? 'hi' : 'en' })), []);
  const setLargeText = useCallback((largeText: boolean) => setPrefs((p) => ({ ...p, largeText })), []);
  const setHighContrast = useCallback((highContrast: boolean) => setPrefs((p) => ({ ...p, highContrast })), []);
  const setIdleLockMinutes = useCallback((idleLockMinutes: number) => setPrefs((p) => ({ ...p, idleLockMinutes })), []);

  const t = useCallback(
    (key: string) => TRANSLATIONS[prefs.language][key] ?? TRANSLATIONS.en[key] ?? key,
    [prefs.language],
  );

  const value = useMemo(
    () => ({
      ...prefs,
      setTheme,
      toggleTheme,
      setLanguage,
      toggleLanguage,
      setLargeText,
      setHighContrast,
      setIdleLockMinutes,
      t,
    }),
    [prefs, setTheme, toggleTheme, setLanguage, toggleLanguage, setLargeText, setHighContrast, setIdleLockMinutes, t],
  );

  return <PreferencesContext.Provider value={value}>{children}</PreferencesContext.Provider>;
}

export function usePreferences(): PreferencesContextValue {
  const ctx = useContext(PreferencesContext);
  if (!ctx) throw new Error('usePreferences must be used within PreferencesProvider');
  return ctx;
}
