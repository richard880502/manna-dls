import type { SchoolTrack } from "./auth";

/** 知識庫條目與教師備課經驗的適用類型；both＝各類型共用。 */
export type ItemTrack = SchoolTrack | "both";

export interface ImportResult {
  imported: number;
  sha256: string;
}

/** 語意索引（Phase 2.4）：目前設定的模型下，有多少使用中的條目已建立向量。 */
export type JobStatus = "running" | "done" | "failed";

export interface Page<T> {
  total: number;
  items: T[];
}

/**
 * Why a row is in a search's results (docs/SEARCH.md). Present only while the search text has
 * terms. `fields` names where a term occurred (title, category, tags, note, kind, material, code,
 * topic, summary, details, text…; `similar` = no word matched but the text is close in meaning, and
 * `snippet` is then its closest passage); `snippet` is the passage of the full text around the first hit
 * (「…」 where it is cut), or null.
 */
export interface SearchMatch {
  fields: string[];
  snippet: string | null;
}
