import {
  Activity,
  AlertCircle,
  BarChart3,
  Building2,
  FolderKanban,
  Plus,
  Settings,
  UserPlus,
} from 'lucide-react';
import { type ReactNode } from 'react';
import { useNavigate } from 'react-router-dom';
import { DesktopShell, type Crumb, type NavItem } from '../../components/layout/DesktopShell';
import { Button } from '../../components/ui/Primitives';
import { useAuth } from '../../context/AuthContext';
import { usePreferences } from '../../context/PreferencesContext';

export function HospitalLayout({
  breadcrumbs,
  hidePrimaryAction = false,
  children,
}: {
  breadcrumbs: Crumb[];
  hidePrimaryAction?: boolean;
  children: ReactNode;
}) {
  const { t } = usePreferences();
  const { hasRole } = useAuth();
  const navigate = useNavigate();

  const canCreate = hasRole(['ADMISSION_CLERK', 'BILLING_EXEC', 'HOSPITAL_ADMIN']);

  const navItems: NavItem[] = [
    { to: '/hospital', label: t('nav.liveBoard'), icon: <Activity className="h-4 w-4" />, end: true },
    ...(canCreate
      ? [{ to: '/hospital/verify', label: t('nav.newVerification'), icon: <UserPlus className="h-4 w-4" /> }]
      : []),
    { to: '/hospital/cases', label: t('nav.cases'), icon: <FolderKanban className="h-4 w-4" /> },
    { to: '/hospital/escalations', label: t('nav.escalations'), icon: <AlertCircle className="h-4 w-4" /> },
    { to: '/hospital/dashboard', label: t('nav.dashboard'), icon: <BarChart3 className="h-4 w-4" /> },
    { to: '/hospital/insurers', label: t('nav.insurers'), icon: <Building2 className="h-4 w-4" /> },
    { to: '/hospital/settings', label: t('nav.settings'), icon: <Settings className="h-4 w-4" /> },
  ];

  const primaryAction =
    !hidePrimaryAction && canCreate ? (
      <Button
        variant="primary"
        size="sm"
        onClick={() => navigate('/hospital/verify')}
        icon={<Plus className="h-4 w-4" aria-hidden="true" />}
      >
        {t('nav.newVerification')}
      </Button>
    ) : undefined;

  return (
    <DesktopShell
      portalName="Hospital"
      navItems={navItems}
      breadcrumbs={[{ label: 'Hospital', to: '/hospital' }, ...breadcrumbs]}
      primaryAction={primaryAction}
    >
      {children}
    </DesktopShell>
  );
}
