import type {
  CurriculumQuery,
  CurriculumSearchResult,
  EmbeddingStatus,
  HiddenExample,
  KnowledgeImportResult,
  KnowledgeItemRow,
  KnowledgeItemsQuery,
  KnowledgeSummary,
  Page,
  RetireDemoResult,
  VocabularyItemsQuery,
  VocabularyRow,
} from "./types";
import { get, importCsv, post, put, request } from "./http";

export const knowledgeApi = {
  // 知識庫與詞彙（Phase 2.0）：教師查詢
  /** 課綱條目：依關鍵字排序；沒有關鍵字時依代碼列出。預設高中、英語相關科目。 */
  searchCurriculum: (query: CurriculumQuery = {}) =>
    get<CurriculumSearchResult>("/knowledge/curriculum", query),
  // 知識庫管理（主持人或知識庫管理員）
  knowledge: {
    summary: () => get<KnowledgeSummary>("/admin/knowledge/summary"),
    importItems: (csv: string, dryRun: boolean) => importCsv<KnowledgeImportResult>("/admin/knowledge/import", csv, dryRun),
    importVocabulary: (csv: string, dryRun: boolean) => importCsv<KnowledgeImportResult>("/admin/vocabulary/import", csv, dryRun),
    /** 語意索引的涵蓋率與最近一次建立 */
    embeddings: () => get<EmbeddingStatus>("/admin/knowledge/embeddings"),
    /** 在背景建立語意索引（只補缺少或過期的；force 全部重做），回 202 */
    rebuildEmbeddings: (force = false) =>
      post<EmbeddingStatus>("/admin/knowledge/embeddings/rebuild", { force }),
    retireDemo: (dryRun: boolean) =>
      request<RetireDemoResult>("POST", "/admin/knowledge/retire-demo", { query: { dry_run: String(dryRun) } }),
    hiddenExamples: () => get<{ items: HiddenExample[] }>("/admin/hidden-examples"),
    /** 隱藏或恢復顯示一個例句（試題的不能隱藏） */
    setExampleHidden: (key: string, hidden: boolean) =>
      put<{ key: string; hidden: boolean }>("/admin/hidden-examples", { key, hidden }),
    items: (query: KnowledgeItemsQuery = {}) =>
      get<Page<KnowledgeItemRow>>("/admin/knowledge/items", query),
    vocabulary: (query: VocabularyItemsQuery = {}) =>
      get<Page<VocabularyRow>>("/admin/vocabulary/items", query),
  },
};
