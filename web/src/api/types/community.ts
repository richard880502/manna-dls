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
  /** 作者有寫說明（卡片上的「有說明」）；開關關閉時沒有這個欄位或是 false */
  has_note?: boolean;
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
  /** 說明、連結、圖片：開關關閉時是空的（或沒有這些欄位） */
  note?: string;
  links?: PostLink[];
  images?: PostImage[];
  /** 主持人把這則分享隱藏了 */
  hidden?: boolean;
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
  note?: string;
  links?: PostLink[];
  images?: PostImage[];
}

export interface CommunityShareRequest {
  shared: boolean;
  name?: CommunityShareName;
  allow_remix?: boolean;
  /** 只在「說明與資源」開關開啟時才送；不送＝不變，送了就整份取代 */
  note?: string;
  links?: PostLink[];
}

export interface CommunityShareState {
  id: number;
  shared: boolean;
  shared_at: string | null;
  name: CommunityShareName | null;
  allow_remix: boolean;
  post_id?: number | null;
  note?: string;
  links?: PostLink[];
  images?: PostImage[];
}

export interface CommunitySettings {
  enabled: boolean;
  /** 第二個開關；舊伺服器沒有這個欄位 */
  resources_enabled?: boolean;
}

// ---- 說明、連結、圖片與資源貼文 ----

export type PostLinkKind = "video" | "article" | "other";

export interface PostLink {
  url: string;
  /** 可以是空的：畫面上改顯示網站名稱 */
  label: string;
  kind: PostLinkKind;
}

/** 貼文的一張圖；圖檔要帶權杖另外讀（GET /community/post-images/{id}） */
export interface PostImage {
  id: number;
  width: number;
  height: number;
}

/** 資源牆上的一張卡片 */
export interface ResourceCard {
  id: number;
  title: string;
  owner_name: string;
  shared_at: string;
  saves: number;
  is_mine: boolean;
  saved: boolean;
  /** 內文的前 140 字；搜尋時的片段放在 `match` */
  excerpt: string;
  links: PostLink[];
  images: PostImage[];
  match?: SearchMatch | null;
  /** 只有我的收藏 */
  saved_at?: string;
}

export interface ResourceDetail extends ResourceCard {
  body: string;
}

export interface ResourcePage {
  items: ResourceCard[];
  total: number;
  limit: number;
  offset: number;
  /** 只有我的收藏 */
  unavailable?: number;
}

export type ResourceSort = "newest" | "saved" | "relevance";

export interface ResourceQuery {
  q?: string;
  sort?: ResourceSort;
  limit?: number;
  offset?: number;
}

/** 我的分享裡的一則資源 */
export interface ResourceMine {
  id: number;
  title: string;
  body: string;
  links: PostLink[];
  images: PostImage[];
  name: CommunityShareName | null;
  shared: boolean;
  shared_at: string | null;
  hidden: boolean;
  saves: number;
  updated_at: string;
}

export interface ResourceMinePage {
  items: ResourceMine[];
  total: number;
  limit: number;
  offset: number;
}

export interface ResourceRequest {
  title?: string;
  body?: string;
  links?: PostLink[];
  name?: CommunityShareName;
  shared?: boolean;
}

/** 主持人的「社群貼文」清單裡的一列（兩種貼文都有） */
export interface AdminCommunityPost {
  post_id: number;
  kind: "worksheet" | "resource";
  /** 學習單貼文沒有自己的標題時可能是空的 */
  title: string;
  /** 作者的研究代號（主持人在各個儀表板本來就看得到） */
  research_id: string;
  shared_at: string;
  hidden: boolean;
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
