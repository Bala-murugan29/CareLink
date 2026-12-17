import {
  ArrowLeftRight,
  ChevronRight,
  Globe,
  Lock,
  LogOut,
  Menu,
  Moon,
  Sun,
  X,
} from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { Link, NavLink, useNavigate } from 'react-router-dom';
import { ROLE_PRESETS, useAuth } from '../../context/AuthContext';
import { usePreferences } from '../../context/PreferencesContext';
import { useOfflineCaseQueue, useOnlineStatus } from '../../hooks/useAsyncQuery';
import { BrandMark } from '../BrandMark';
import { DeskLockOverlay } from '../domain/DeskLockOverlay';
import { Modal, OfflineBanner } from '../ui/Primitives';

export interface NavItem {
  to: string;
  label: string;
  icon: ReactNode;
  end?: boolean;
}

export interface Crumb {
  label: string;
  to?: string;
}

export function DesktopShell({
  portalName,
  navItems,
  breadcrumbs,
  primaryAction,
  children,
}: {
  portalName: string;
  navItems: NavItem[];
  breadcrumbs: Crumb[];
  primaryAction?: ReactNode;
  children: ReactNode;
}) {
  const { session, enterReviewRole, signOut, lockDesk } = useAuth();
  const { theme, toggleTheme, language, toggleLanguage, t } = usePreferences();
  const online = useOnlineStatus();
  const { queue } = useOfflineCaseQueue();
  const navigate = useNavigate();

  const [mobileOpen, setMobileOpen] = useState(false);
  const [switcherOpen, setSwitcherOpen] = useState(false);

  const handleSelectRole = (presetId: string) => {
    const preset = enterReviewRole(presetId);
    setSwitcherOpen(false);
    setMobileOpen(false);
    if (preset) navigate(preset.defaultRoute);
  };

  const sidebarContent = (
    <div className="flex h-full flex-col bg-surface text-ink">
      <div className="flex h-14 items-center justify-between border-b border-line px-4">
        <Link to={navItems[0]?.to || '/'} className="flex items-center gap-2.5 whitespace-nowrap focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary">
          <BrandMark className="h-6 w-6 shrink-0 text-ink" />
          <span className="font-display text-base font-semibold tracking-tight text-ink">CareLink</span>
        </Link>
        <span className="pr-9 text-xs font-medium text-muted lg:pr-0">{portalName}</span>
      </div>

      <nav aria-label={`${portalName} navigation`} className="flex-1 space-y-0.5 overflow-y-auto px-3 py-4">
        {navItems.map((item) => (
          <NavLink
            key={item.to}
            to={item.to}
            end={item.end}
            onClick={() => setMobileOpen(false)}
            className={({ isActive }) =>
              `flex min-h-[40px] items-center gap-3 whitespace-nowrap rounded-md px-3 py-2 text-sm font-medium transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary ${
                isActive ? 'bg-primary-soft text-primary' : 'text-muted hover:bg-subtle hover:text-ink'
              }`
            }
          >
            <span className="shrink-0" aria-hidden="true">
              {item.icon}
            </span>
            <span className="truncate">{item.label}</span>
          </NavLink>
        ))}
      </nav>

      <div className="border-t border-line p-3 space-y-3">
        <div className="flex items-center justify-between gap-2 px-1">
          <div className="min-w-0">
            <p className="truncate text-xs font-semibold text-ink">{session?.full_name || 'Guest'}</p>
            <p className="truncate text-[11px] text-muted">
              {session?.mode === 'review' ? `${session.role.replace(/_/g, ' ')} · Review` : session?.organization}
            </p>
          </div>
          <button
            type="button"
            onClick={() => setSwitcherOpen(true)}
            title="Switch portal or role"
            aria-label="Switch portal or role"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-line text-muted transition-colors hover:bg-subtle hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            <ArrowLeftRight className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>

        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={toggleTheme}
            className="inline-flex min-h-[34px] items-center justify-center gap-1.5 rounded-md border border-line bg-canvas px-2 text-xs font-medium text-ink transition-colors hover:bg-subtle focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            {theme === 'dark' ? <Sun className="h-3.5 w-3.5" aria-hidden="true" /> : <Moon className="h-3.5 w-3.5" aria-hidden="true" />}
            <span className="truncate">{theme === 'dark' ? t('common.lightMode') : t('common.darkMode')}</span>
          </button>
          <button
            type="button"
            onClick={toggleLanguage}
            className="inline-flex min-h-[34px] items-center justify-center gap-1.5 rounded-md border border-line bg-canvas px-2 text-xs font-medium text-ink transition-colors hover:bg-subtle focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            <Globe className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{language === 'en' ? 'हिन्दी' : 'English'}</span>
          </button>
        </div>

        <div className="flex items-center justify-between border-t border-line pt-2 text-xs">
          <button
            type="button"
            onClick={lockDesk}
            className="inline-flex items-center gap-1.5 px-1 py-1 font-medium text-muted transition-colors hover:text-ink"
          >
            <Lock className="h-3.5 w-3.5" aria-hidden="true" />
            {t('common.lockDesk')}
          </button>
          <button
            type="button"
            onClick={() => {
              signOut();
              navigate('/login');
            }}
            className="inline-flex items-center gap-1.5 px-1 py-1 font-medium text-muted transition-colors hover:text-ink"
          >
            <LogOut className="h-3.5 w-3.5" aria-hidden="true" />
            {t('common.signOut')}
          </button>
        </div>
      </div>
    </div>
  );

  return (
    <div className="flex min-h-screen bg-canvas text-ink">
      {/* Desktop sidebar */}
      <aside className="no-print hidden w-[248px] shrink-0 border-r border-line lg:fixed lg:inset-y-0 lg:left-0 lg:block">
        {sidebarContent}
      </aside>

      {/* Mobile drawer */}
      {mobileOpen && (
        <div className="no-print fixed inset-0 z-40 flex lg:hidden">
          <div className="fixed inset-0 bg-black/50" onClick={() => setMobileOpen(false)} />
          <aside className="relative z-10 flex w-[264px] max-w-[85vw] flex-col border-r border-line bg-surface">
            <button
              type="button"
              onClick={() => setMobileOpen(false)}
              aria-label="Close navigation menu"
              className="absolute top-3 right-3 z-20 flex h-8 w-8 items-center justify-center rounded-md text-muted hover:bg-subtle hover:text-ink"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
            {sidebarContent}
          </aside>
        </div>
      )}

      {/* Main viewport */}
      <div className="flex min-w-0 flex-1 flex-col lg:pl-[248px]">
        <header className="no-print sticky top-0 z-30 flex h-14 items-center justify-between gap-4 border-b border-line bg-surface/95 px-4 backdrop-blur-sm sm:px-6">
          <div className="flex min-w-0 items-center gap-3">
            <button
              type="button"
              onClick={() => setMobileOpen(true)}
              aria-label="Open navigation menu"
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md text-muted hover:bg-subtle hover:text-ink lg:hidden"
            >
              <Menu className="h-5 w-5" aria-hidden="true" />
            </button>
            <nav aria-label="Breadcrumb" className="flex min-w-0 items-center gap-1.5 text-sm">
              {breadcrumbs.map((crumb, idx) => {
                const isLast = idx === breadcrumbs.length - 1;
                return (
                  <span key={`${crumb.label}-${idx}`} className="flex min-w-0 items-center gap-1.5">
                    {idx > 0 && <ChevronRight className="h-3.5 w-3.5 shrink-0 text-muted" aria-hidden="true" />}
                    {crumb.to && !isLast ? (
                      <Link to={crumb.to} className="truncate whitespace-nowrap text-muted transition-colors hover:text-ink">
                        {crumb.label}
                      </Link>
                    ) : (
                      <span className="truncate whitespace-nowrap font-medium text-ink">{crumb.label}</span>
                    )}
                  </span>
                );
              })}
            </nav>
          </div>

          <div className="flex shrink-0 items-center gap-2">{primaryAction}</div>
        </header>

        {!online && (
          <OfflineBanner pendingCount={queue.length} onRetryQueue={() => navigate('/hospital')} />
        )}

        <main className="mx-auto w-full max-w-[1360px] flex-1 px-4 py-6 sm:px-6 lg:px-8">
          {children}
        </main>
      </div>

      <Modal
        open={switcherOpen}
        onClose={() => setSwitcherOpen(false)}
        title="Switch portal or review role"
        description="Inspect role-scoped views across all four CareLink portals. Live API requests continue targeting the configured backend."
        maxWidth="max-w-2xl"
      >
        <div className="grid gap-6 sm:grid-cols-2">
          {(['hospital', 'insurer', 'oncall', 'patient'] as const).map((portalKey) => {
            const group = ROLE_PRESETS.filter((r) => r.portal === portalKey);
            const heading =
              portalKey === 'hospital'
                ? 'Hospital app'
                : portalKey === 'insurer'
                  ? 'Insurer app'
                  : portalKey === 'oncall'
                    ? 'Mobile on-call'
                    : 'Patient portal';
            return (
              <div key={portalKey} className="space-y-2">
                <h3 className="text-xs font-semibold text-muted">{heading}</h3>
                <div className="divide-y divide-line rounded-lg border border-line bg-canvas/40">
                  {group.map((preset) => {
                    const current = session?.portal === preset.portal && session?.role === preset.role;
                    return (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={() => handleSelectRole(preset.id)}
                        className={`flex w-full flex-col items-start gap-0.5 px-3.5 py-2.5 text-left transition-colors hover:bg-subtle focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-primary ${
                          current ? 'bg-primary-soft/60' : ''
                        }`}
                      >
                        <span className="text-sm font-medium text-ink">
                          {preset.label}
                          {current && <span className="ml-2 text-xs text-primary">Active</span>}
                        </span>
                        <span className="text-xs text-muted">{preset.description}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      </Modal>

      <DeskLockOverlay />
    </div>
  );
}
