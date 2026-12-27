import type { ReactNode } from "react";
import { Navigate, Route, Routes, useLocation } from "react-router";
import { safeNext } from "./lib/googleLogin";
import { RouteTitle } from "./lib/routeTitle";
import { DemoBanner, ErrorText, Loading } from "./components/common";
import { Layout } from "./components/Layout";
import { WithSavedNotice } from "./components/community/SavedNotice";
import { AppProvider, useApp } from "./context/AppContext";
import { AboutPage } from "./pages/AboutPage";
import { AdminLibraryPage } from "./pages/AdminLibraryPage";
import { AdminPage } from "./pages/AdminPage";
import { ClassPage } from "./pages/ClassPage";
import { ClassesPage } from "./pages/ClassesPage";
import { CommunityPage } from "./pages/CommunityPage";
import { SettingsPage } from "./pages/SettingsPage";
import { StartPage } from "./pages/StartPage";
import { WelcomePage } from "./pages/WelcomePage";
import { TeacherCardPage } from "./pages/TeacherCardPage";
import { CorePage } from "./pages/CorePage";
import { CreatePage } from "./pages/CreatePage";
import { DifferentiatedPage } from "./pages/DifferentiatedPage";
import { KnowledgePage } from "./pages/KnowledgePage";
import { LessonPage } from "./pages/LessonPage";
import { LibraryPage } from "./pages/LibraryPage";
import { GoogleLoginPage } from "./pages/GoogleLoginPage";
import { LoginPage } from "./pages/LoginPage";
import { MaterialsPage } from "./pages/MaterialsPage";
import { PrepHomePage } from "./pages/PrepHomePage";
import { DraftReviewOpenPage, DraftReviewPage } from "./pages/DraftReviewPage";
import { PrepListPage } from "./pages/PrepListPage";
import { PrepSessionPage } from "./pages/PrepSessionPage";
import { PrivacyPage } from "./pages/PrivacyPage";
import { ResearchInfoPage } from "./pages/ResearchInfoPage";
import { TermsPage } from "./pages/TermsPage";
import { RecordIndexPage } from "./pages/RecordIndexPage";
import { ReferencePage } from "./pages/ReferencePage";
import { RemotePage } from "./pages/RemotePage";
import { RunConsolePage } from "./pages/RunConsolePage";
import { RunReviewPage } from "./pages/RunReviewPage";
import { TemplatePage } from "./pages/TemplatePage";
import { TemplatesPage } from "./pages/TemplatesPage";
import { UnitPage } from "./pages/UnitPage";
import { WorksheetOpenPage } from "./pages/WorksheetOpenPage";

function RequireAuth({ children }: { children: ReactNode }) {
  const { token, teacher, authChecked, authError, retryAuth, logout } = useApp();
  const { pathname, search, hash } = useLocation();
  if (!token) {
    const next = safeNext(pathname + search + hash);
    return <Navigate to={next === "/" ? "/login" : `/login?next=${encodeURIComponent(next)}`} replace />;
  }
  if (!teacher) {
    if (!authChecked) {
      return (
        <div className="login-shell">
          <RouteTitle pathname={pathname} search={search} />
          <Loading label="正在確認登入狀態…" />
        </div>
      );
    }
    return (
      <>
        <DemoBanner />
        <div className="login-shell">
          <section className="login-card">
            <ErrorText message={authError ?? "無法取得登入資訊，請稍後再試。"} />
            <div className="button-row">
              <button type="button" className="primary-button" onClick={retryAuth}>
                重試
              </button>
              <button type="button" className="ghost-button" onClick={() => void logout()}>
                重新登入
              </button>
            </div>
          </section>
        </div>
      </>
    );
  }
  return <>{children}</>;
}

export function AppRoutes() {
  return (
    <Routes>
      <Route path="/login" element={<LoginPage />} />
      {/* Google sends the browser back here (through the API) with a one-time ticket cookie. */}
      <Route path="/login/google" element={<GoogleLoginPage />} />
      <Route path="/privacy" element={<PrivacyPage />} />
      {/* Read before an account exists (#710). */}
      <Route path="/terms" element={<TermsPage />} />
      <Route path="/research-info" element={<ResearchInfoPage />} />
      {/* No sign-in needed: what the site is, for a teacher who comes for the first time (#547). */}
      <Route path="/about" element={<AboutPage />} />
      {/* Phone remote opened from the QR code: no teacher login, run-scoped token only. */}
      <Route path="/remote" element={<RemotePage />} />
      <Route
        element={
          <RequireAuth>
            <Layout />
          </RequireAuth>
        }
      >
        {/* 首頁: the four prep cards, draft review and recent sessions. */}
        <Route index element={<PrepHomePage />} />
        {/* 引導開始: one question per card, then the prep conversation. */}
        <Route path="start/:tool" element={<StartPage />} />
        {/* 建立: one generator per tool (閱讀理解題, 差異化學習單, 課堂活動, 教學套件, 完整學習單). */}
        <Route path="create" element={<Navigate to="/create/comprehension" replace />} />
        <Route path="create/tiered" element={<DifferentiatedPage />} />
        <Route path="create/:tool" element={<CreatePage />} />
        <Route path="prep" element={<PrepListPage />} />
        <Route path="prep/:sessionId" element={<PrepSessionPage />} />
        <Route path="draft-reviews" element={<DraftReviewOpenPage />} />
        <Route path="draft-reviews/:reviewId" element={<DraftReviewPage />} />
        <Route path="classes" element={<ClassesPage />} />
        <Route path="classes/:classId" element={<ClassPage />} />
        {/* 備課庫 (every unit, to reuse one in another class) is reached from 班級, not the top bar. */}
        <Route path="units" element={<LibraryPage />} />
        {/* 資源: 平台教材 (the knowledge base), 我的教材, 學習單範本 (平台範本 | 我的範本). */}
        <Route path="reference" element={<ReferencePage />} />
        {/* /materials#templates (the old 我的版型) goes on to /templates?tab=mine. */}
        <Route path="materials" element={<MaterialsPage />} />
        <Route path="templates" element={<TemplatesPage />} />
        <Route path="templates/:templateId" element={<TemplatePage />} />
        {/* Old links keep working: /library and /plan were the library; removed pages fall through to home. */}
        <Route path="library" element={<Navigate to="/units" replace />} />
        <Route path="plan" element={<Navigate to="/units" replace />} />
        <Route path="units/:unitId" element={<UnitPage />} />
        <Route path="units/:unitId/core" element={<CorePage />} />
        <Route path="lessons/:lessonId" element={<LessonPage />} />
        <Route path="record" element={<RecordIndexPage />} />
        <Route path="runs/:runId" element={<RunConsolePage />} />
        <Route path="runs/:runId/review" element={<RunReviewPage />} />
        <Route path="worksheets" element={<Navigate to="/prep" replace />} />
        <Route path="worksheets/:worksheetId" element={<WorksheetOpenPage />} />
        {/* 我的備課偏好 moved into 個人設定 (#597). */}
        <Route path="preferences" element={<Navigate to="/settings/preferences" replace />} />
        <Route path="settings" element={<SettingsPage />} />
        <Route path="settings/preferences" element={<SettingsPage tab="preferences" />} />
        <Route path="welcome" element={<WelcomePage />} />
        <Route element={<WithSavedNotice />}>
          <Route path="community" element={<CommunityPage />} />
          <Route path="community/teachers/:key" element={<TeacherCardPage />} />
        </Route>
        {/* 我的名片 moved into 個人設定. */}
        <Route path="community/my-card" element={<Navigate to="/settings#about" replace />} />
        <Route path="admin" element={<AdminPage />} />
        {/* 教材與範本管理: pi and kb_manager seed 平台教材 and the platform 學習單範本. */}
        <Route path="admin/library" element={<AdminLibraryPage />} />
        <Route path="knowledge" element={<KnowledgePage />} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  );
}

export function App() {
  return (
    <AppProvider>
      <AppRoutes />
    </AppProvider>
  );
}
