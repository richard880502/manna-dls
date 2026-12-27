import { useId, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { api } from "../api/client";
import { AccountRoles } from "../components/admin/AccountRoles";
import { AdminOverview } from "../components/admin/AdminOverview";
import { AiDailyLimit } from "../components/admin/AiDailyLimit";
import { AiModelSettings } from "../components/admin/AiModelSettings";
import { AnnouncementsAdmin } from "../components/admin/AnnouncementsAdmin";
import { BlindTestSettings } from "../components/admin/BlindTestSettings";
import { CommunitySettings, PlatformSettings } from "../components/admin/AdminSwitchCard";
import { CommunityCards } from "../components/admin/CommunityCards";
import { CommunityPosts } from "../components/admin/CommunityPosts";
import { CoreExamplesAdmin } from "../components/admin/CoreExamplesAdmin";
import { CsvImport } from "../components/admin/CsvImport";
import { MemorySettings } from "../components/admin/MemorySettings";
import { PromptsEditor } from "../components/admin/PromptsEditor";
import { ResearchStatements } from "../components/admin/ResearchStatements";
import { KB_MANAGER_NOTE } from "../components/admin/roles";
import { ErrorText } from "../components/common";
import { Tabs } from "../components/Tabs";
import { useApp } from "../context/AppContext";
import { can } from "../lib/permissions";
import { useDocumentTitle } from "../lib/useDocumentTitle";

type AdminTab = "overview" | "accounts" | "announcements" | "settings" | "prompts" | "examples" | "import";
const ADMIN_TABS: ReadonlyArray<readonly [AdminTab, string]> = [
  ["overview", "總覽"],
  ["accounts", "帳號"],
  ["announcements", "公告"],
  ["settings", "模型與研究設定"],
  ["prompts", "提示詞"],
  ["examples", "CoRe 範例"],
  ["import", "匯入"],
];

function tabFromParam(value: string | null): AdminTab {
  return ADMIN_TABS.find(([key]) => key === value)?.[0] ?? "overview";
}

/** 後台管理 (/admin, pi): tabs kept in `?tab=` — 總覽 (no param), accounts, announcements, settings, prompts, examples, import. */
export function AdminPage() {
  useDocumentTitle("後台管理");
  const { teacher, communityEnabled } = useApp();
  const ids = useId();
  const [params, setParams] = useSearchParams();
  const [modelRevision, setModelRevision] = useState(0);
  if (!can(teacher, "administer")) {
    return <ErrorText message="這個頁面只開放給計畫主持人。" />;
  }
  const tab = tabFromParam(params.get("tab"));
  return (
    <section className="admin-page">
      <div className="page-intro">
        <h1>後台管理</h1>
        <p>
          管理帳號、模型與研究設定、提示詞和備課經驗。課綱條目與詞彙表在
          <Link to="/knowledge?tab=curriculum">知識庫</Link>。
        </p>
      </div>
      <Tabs
        label="後台管理的內容"
        tabs={ADMIN_TABS}
        current={tab}
        panelId={`${ids}-panel`}
        onChange={(next) => setParams(next === "overview" ? {} : { tab: next }, { replace: true })}
      />
      <div id={`${ids}-panel`} role="tabpanel" aria-labelledby={`${ids}-panel-tab-${tab}`} className="library-tabpanel">
        {tab === "overview" && <AdminOverview />}
        {tab === "accounts" && (
          <>
            <details className="admin-roles-help">
              <summary>各角色能做什麼</summary>
              <p>
                「主持人」可以使用全部後台功能。{KB_MANAGER_NOTE}
              </p>
              <p>角色變更立即生效，對方不必重新登入。</p>
              <p>
                要讓某個 Google 帳戶進到既有的帳號（例如老師換了 Google 帳戶）：先解除原本的綁定，再按「指定 Google Email」填入新的帳戶，對方第一次用它登入時就會進到這個帳號。停用帳號會讓對方立刻登出、不能再登入，內容會保留。
              </p>
            </details>
            <AccountRoles />
          </>
        )}
        {tab === "announcements" && <AnnouncementsAdmin />}
        {tab === "settings" && (
          <>
            <AiModelSettings onChanged={() => setModelRevision((value) => value + 1)} />
            <BlindTestSettings />
            <AiDailyLimit />
            <MemorySettings refreshVersion={modelRevision} />
            <CommunitySettings />
            {communityEnabled && <CommunityPosts />}
            {communityEnabled && <CommunityCards />}
            <ResearchStatements />
            <PlatformSettings />
          </>
        )}
        {tab === "prompts" && <PromptsEditor />}
        {tab === "examples" && <CoreExamplesAdmin />}
        {tab === "import" && (
          <CsvImport
            title="匯入教師備課經驗"
            columns="case_code,school_track,grade,topic,summary,details,approved"
            inputId="cases-csv"
            upload={api.admin.importTeacherCases}
          />
        )}
      </div>
    </section>
  );
}
