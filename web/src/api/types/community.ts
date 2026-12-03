import type { SearchMatch } from "./common";
import type { WsLevel } from "./worksheet";
import type { WsSheet } from "./worksheetVersions";

// ---- 社群（docs/COMMUNITY.md）----

/** 「改編自 …」：原件的標題，和原作者選擇的顯示名稱（代號或「一位老師」）；沒有別的身分資料 */
export interface CommunityRemixSource {
  id: number;
  title: string;
  owner_name: string;
}

export type CommunityShareName = "code" | "anonymous";

/** 探索、我的收藏的一張卡片，以及預覽的標頭 */
export interface CommunityMeta {
  id: number;
  /** Only while a search is active. */
  match?: SearchMatch | null;
  title: string;
  /** 作者的研究代號，或「一位老師」（作者選匿名時絕不是代號） */
  owner_name: string;
  shared_at: string;
  saves: number;
  remixes: number;
  is_mine: boolean;
  saved: boolean;
  allow_remix: boolean;
  /** worksheet、comprehension、tiered */
  output: string | null;
  levels: WsLevel[];
}

export interface CommunityCard extends CommunityMeta {
  /** 學生版的開頭幾題（縮小畫在封面上）；沒有內容時是 null */
  cover: WsSheet | null;
  /** 只有我的收藏 */
  saved_at?: string;
}

export interface CommunityPage {
  items: CommunityCard[];
  total: number;
  limit: number;
  offset: number;
  /** 只有我的收藏：已經取消分享或刪除、現在看不到的收藏數 */
  unavailable?: number;
}

export type CommunitySort = "newest" | "remixed" | "saved" | "relevance";

export interface CommunityQuery {
  q?: string;
  sort?: CommunitySort;
  output?: string;
  level?: string;
  limit?: number;
  offset?: number;
}

/** 我的分享：自己的一份學習單，和它的分享狀態 */
export interface CommunityMine {
  id: number;
  title: string;
  updated_at: string;
  shared: boolean;
  shared_at: string | null;
  name: CommunityShareName | null;
  allow_remix: boolean;
  saves: number;
  remixes: number;
  output: string | null;
  levels: WsLevel[];
  cover: WsSheet | null;
}

export interface CommunityMinePage {
  items: CommunityMine[];
  total: number;
  limit: number;
  offset: number;
}

/** 預覽裡所選版本會印的一個區塊（「挑大題」的選項） */
export interface CommunityPreviewBlock {
  id: string;
  /** 印出的 A、B…；結語卡是 "" */
  label: string;
  title: string;
}

export interface CommunityPreview extends CommunityMeta {
  level: WsLevel;
  blocks: CommunityPreviewBlock[];
  /** 學生版：學習單上印出來的內容，沒有別的 */
  sheet: WsSheet;
}

export interface CommunityShareRequest {
  shared: boolean;
  name?: CommunityShareName;
  allow_remix?: boolean;
}

export interface CommunityShareState {
  id: number;
  shared: boolean;
  shared_at: string | null;
  name: CommunityShareName | null;
  allow_remix: boolean;
}

export interface CommunitySettings {
  enabled: boolean;
}

/** 挑大題合成（POST /api/community/compose）：順序就是新學習單裡區塊的順序 */
export interface CommunityComposeRequest {
  title?: string;
  parts: { worksheet_id: number; block_ids: string[] }[];
}

export interface CommunityAvailability {
  available: number[];
  unavailable: number[];
}
