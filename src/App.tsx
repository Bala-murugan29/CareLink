import type { ReactNode } from 'react';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { ErrorBoundary } from './components/ErrorBoundary';
import { AuthProvider, useAuth } from './context/AuthContext';
import { PreferencesProvider } from './context/PreferencesContext';
import { ToastProvider } from './context/ToastContext';
import { LoginPage } from './pages/LoginPage';
import { HospitalCaseDetail } from './pages/hospital/HospitalCaseDetail';
import { HospitalCasesList } from './pages/hospital/HospitalCasesList';
import { HospitalDashboard } from './pages/hospital/HospitalDashboard';
import { HospitalEscalations } from './pages/hospital/HospitalEscalations';
import { HospitalInsurers } from './pages/hospital/HospitalInsurers';
import { HospitalLiveBoard } from './pages/hospital/HospitalLiveBoard';
import { HospitalNewVerification } from './pages/hospital/HospitalNewVerification';
import { HospitalSettings } from './pages/hospital/HospitalSettings';
import { InsurerAuditSearch } from './pages/insurer/InsurerAuditSearch';
import { InsurerDashboard } from './pages/insurer/InsurerDashboard';
import { InsurerHospitalNetwork } from './pages/insurer/InsurerHospitalNetwork';
import { InsurerOpsBoard } from './pages/insurer/InsurerOpsBoard';
import { InsurerRequestsLog } from './pages/insurer/InsurerRequestsLog';
import { InsurerReviewDetail } from './pages/insurer/InsurerReviewDetail';
import { InsurerReviewQueue } from './pages/insurer/InsurerReviewQueue';
import { InsurerRiskFlags } from './pages/insurer/InsurerRiskFlags';
import { InsurerRules } from './pages/insurer/InsurerRules';
import { InsurerSettings } from './pages/insurer/InsurerSettings';
import { OncallPortal } from './pages/oncall/OncallPortal';
import { PatientPortal } from './pages/patient/PatientPortal';

function RequireStaff({ children }: { children: ReactNode }) {
  const { session } = useAuth();
  if (!session) return <Navigate to="/login" replace />;
  return <>{children}</>;
}

function HomeRedirect() {
  const { session } = useAuth();
  if (!session) return <Navigate to="/login" replace />;
  if (session.portal === 'insurer') return <Navigate to="/insurer" replace />;
  if (session.portal === 'oncall') return <Navigate to="/oncall" replace />;
  if (session.portal === 'patient') return <Navigate to="/patient" replace />;
  return <Navigate to="/hospital" replace />;
}

function AppRoutes() {
  return (
    <Routes>
      <Route path="/" element={<HomeRedirect />} />
      <Route path="/login" element={<LoginPage />} />

      {/* Hospital App */}
      <Route path="/hospital" element={<RequireStaff><HospitalLiveBoard /></RequireStaff>} />
      <Route path="/hospital/verify" element={<RequireStaff><HospitalNewVerification /></RequireStaff>} />
      <Route path="/hospital/cases" element={<RequireStaff><HospitalCasesList /></RequireStaff>} />
      <Route path="/hospital/cases/:caseId" element={<RequireStaff><HospitalCaseDetail /></RequireStaff>} />
      <Route path="/hospital/escalations" element={<RequireStaff><HospitalEscalations /></RequireStaff>} />
      <Route path="/hospital/dashboard" element={<RequireStaff><HospitalDashboard /></RequireStaff>} />
      <Route path="/hospital/insurers" element={<RequireStaff><HospitalInsurers /></RequireStaff>} />
      <Route path="/hospital/settings" element={<RequireStaff><HospitalSettings /></RequireStaff>} />

      {/* Insurer App */}
      <Route path="/insurer" element={<RequireStaff><InsurerOpsBoard /></RequireStaff>} />
      <Route path="/insurer/reviews" element={<RequireStaff><InsurerReviewQueue /></RequireStaff>} />
      <Route path="/insurer/reviews/:reviewId" element={<RequireStaff><InsurerReviewDetail /></RequireStaff>} />
      <Route path="/insurer/requests" element={<RequireStaff><InsurerRequestsLog /></RequireStaff>} />
      <Route path="/insurer/hospitals" element={<RequireStaff><InsurerHospitalNetwork /></RequireStaff>} />
      <Route path="/insurer/rules" element={<RequireStaff><InsurerRules /></RequireStaff>} />
      <Route path="/insurer/flags" element={<RequireStaff><InsurerRiskFlags /></RequireStaff>} />
      <Route path="/insurer/audit" element={<RequireStaff><InsurerAuditSearch /></RequireStaff>} />
      <Route path="/insurer/dashboard" element={<RequireStaff><InsurerDashboard /></RequireStaff>} />
      <Route path="/insurer/settings" element={<RequireStaff><InsurerSettings /></RequireStaff>} />

      {/* Mobile On-Call */}
      <Route path="/oncall" element={<RequireStaff><OncallPortal /></RequireStaff>} />
      <Route path="/oncall/:reviewId" element={<RequireStaff><OncallPortal /></RequireStaff>} />

      {/* Patient Portal (public direct links from SMS/WhatsApp) */}
      <Route path="/patient" element={<PatientPortal />} />
      <Route path="/patient/consent" element={<PatientPortal />} />
      <Route path="/patient/consent/:caseId" element={<PatientPortal />} />
      <Route path="/patient/status" element={<PatientPortal />} />
      <Route path="/patient/status/:caseId" element={<PatientPortal />} />
      <Route path="/patient/access" element={<PatientPortal />} />
      <Route path="/patient/access/:caseId" element={<PatientPortal />} />

      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}

export default function App() {
  return (
    <ErrorBoundary>
      <PreferencesProvider>
        <ToastProvider>
          <AuthProvider>
            <BrowserRouter>
              <AppRoutes />
            </BrowserRouter>
          </AuthProvider>
        </ToastProvider>
      </PreferencesProvider>
    </ErrorBoundary>
  );
}
