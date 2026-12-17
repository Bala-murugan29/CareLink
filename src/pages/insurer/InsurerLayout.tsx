import {
  Activity,
  BarChart3,
  Building2,
  ClipboardCheck,
  FileSearch,
  Flag,
  ListOrdered,
  Scale,
  Settings,
} from 'lucide-react';
import type { ReactNode } from 'react';
import { DesktopShell, type Crumb, type NavItem } from '../../components/layout/DesktopShell';
import { usePreferences } from '../../context/PreferencesContext';

export function InsurerLayout({
  breadcrumbs,
  primaryAction,
  children,
}: {
  breadcrumbs: Crumb[];
  primaryAction?: ReactNode;
  children: ReactNode;
}) {
  const { t } = usePreferences();

  const navItems: NavItem[] = [
    { to: '/insurer', label: t('nav.opsBoard'), icon: <Activity className="h-4 w-4" />, end: true },
    { to: '/insurer/reviews', label: t('nav.reviewQueue'), icon: <ClipboardCheck className="h-4 w-4" /> },
    { to: '/insurer/requests', label: t('nav.requestsLog'), icon: <ListOrdered className="h-4 w-4" /> },
    { to: '/insurer/hospitals', label: t('nav.hospitalNetwork'), icon: <Building2 className="h-4 w-4" /> },
    { to: '/insurer/rules', label: t('nav.rules'), icon: <Scale className="h-4 w-4" /> },
    { to: '/insurer/flags', label: t('nav.riskFlags'), icon: <Flag className="h-4 w-4" /> },
    { to: '/insurer/audit', label: t('nav.auditSearch'), icon: <FileSearch className="h-4 w-4" /> },
    { to: '/insurer/dashboard', label: t('nav.dashboard'), icon: <BarChart3 className="h-4 w-4" /> },
    { to: '/insurer/settings', label: t('nav.settings'), icon: <Settings className="h-4 w-4" /> },
  ];

  return (
    <DesktopShell
      portalName="Insurer"
      navItems={navItems}
      breadcrumbs={[{ label: 'Insurer', to: '/insurer' }, ...breadcrumbs]}
      primaryAction={primaryAction}
    >
      {children}
    </DesktopShell>
  );
}
