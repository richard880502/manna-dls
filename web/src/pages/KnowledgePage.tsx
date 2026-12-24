import { useId } from "react";
import { Link,useSearchParams } from "react-router";
import { Icon } from "../components/Icon";
import { KnowledgeGallery } from "../components/knowledge/Gallery";
import { Tabs } from "../components/Tabs";
import { useApp } from "../context/AppContext";
import { can } from "../lib/permissions";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { CurriculumTools } from "../components/knowledge/CurriculumTools";

type KbTab = "materials" | "curriculum";
const KB_TABS: ReadonlyArray<readonly [KbTab, string]> = [
  ["materials", "教材"],
  ["curriculum", "課綱條目與詞彙"],
];

/**
 * 知識庫 (/knowledge, pi and kb_manager): the platform's materials as a wall of cards with
 * previews (教材), and the curriculum items and word list with their imports and the semantic
 * index (課綱條目與詞彙, `?tab=curriculum`). Files are uploaded in 教材與範本管理 (上傳教材).
 */
export function KnowledgePage() {
  useDocumentTitle("知識庫");
  const { teacher } = useApp();
  const ids = useId();
  const [params, setParams] = useSearchParams();
  const tab: KbTab = params.get("tab") === "curriculum" ? "curriculum" : "materials";
  const allowed = can(teacher, "manage_knowledge");

  if (!allowed) {
    return (
      <section aria-labelledby="kb-heading">
        <div className="page-head">
          <h1 id="kb-heading">知識庫</h1>
          <p className="lead">
            這個頁面只開放給計畫主持人和負責知識庫的帳號。需要上傳教材或匯入課綱條目、詞彙表的話，請向計畫主持人申請權限。知識庫的歷屆試題在「平台教材」裡看得到；和試題相關的評分原則、考試說明、答案等，用試題備課時可以從「參考資料」打開。
          </p>
        </div>
        <p className="after-rows">
          <Link className="text-link" to="/reference">
            到平台教材
          </Link>
        </p>
      </section>
    );
  }

  return (
    <section aria-labelledby="kb-heading" className="kb-page">
      <div className="head-row page-head">
        <div>
          <h1 id="kb-heading">知識庫</h1>
          <p className="lead">
            平台上給所有老師參考的教材：歷屆學測、統測英文試題、課綱、詞彙表與考試說明。點一份教材，就能預覽原檔和 Manna 讀到的文字。
          </p>
        </div>
        <Link className="primary-button" to="/admin/library">
          <Icon name="upload" />
          上傳教材
        </Link>
      </div>
      <Tabs
        label="知識庫的內容"
        tabs={KB_TABS}
        current={tab}
        panelId={`${ids}-panel`}
        onChange={(next) => setParams(next === "curriculum" ? { tab: "curriculum" } : {}, { replace: true })}
      />
      <div id={`${ids}-panel`} role="tabpanel" aria-labelledby={`${ids}-panel-tab-${tab}`} className="library-tabpanel">
        {tab === "materials" ? <KnowledgeGallery /> : <CurriculumTools />}
      </div>
    </section>
  );
}
