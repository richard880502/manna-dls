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
  /** 作者有寫說明（卡片上的「有說明」）；第二個開關關閉時是 false */
  has_note: boolean;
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
  /** 自己的說明、連結、圖片：第二個開關關閉時是空的 */
  note: string;
  links: PostLink[];
  images: PostImage[];
  /** 主持人把這則分享隱藏了（仍是 shared，但其他老師看不到） */
  hidden: boolean;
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
  /** 作者的說明、連結、圖片：第二個開關關閉時是空的 */
  note: string;
  links: PostLink[];
  images: PostImage[];
  /** 連到這份學習單的資源（只有標題） */
  resources?: { id: number; title: string }[];
}

export interface CommunityShareRequest {
  shared: boolean;
  name?: CommunityShareName;
  allow_remix?: boolean;
  /** 只在「說明與資源」開關開啟時才送；不送＝不變，送了就整份取代 */
  note?: string;
  links?: PostLink[];
  /** 要留下的圖片（依序）：這些在儲存時才公開，貼文其他的圖片（沒列的新上傳、被移除的）一起刪掉；不送＝不變 */
  images?: number[];
}

export interface CommunityShareState {
  /** 學習單的編號 */
  id: number;
  /** 帶著分享狀態、說明與圖片的貼文；還沒有時是 null */
  post_id: number | null;
  shared: boolean;
  shared_at: string | null;
  name: CommunityShareName | null;
  allow_remix: boolean;
  /** 主持人隱藏了：仍是 shared，但其他老師看不到；老師自己再分享也不會解除 */
  hidden: boolean;
  /** 第二個開關關閉時是空的 */
  note: string;
  links: PostLink[];
  images: PostImage[];
}

export interface CommunitySettings {
  enabled: boolean;
  /** 第二個開關（說明文字與資源分享），預設開啟 */
  resources_enabled: boolean;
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
  /** 只有自己的草稿或已取消分享的（打開詳情時）是 null */
  shared_at: string | null;
  saves: number;
  is_mine: boolean;
  saved: boolean;
  /** 內文的前 140 字；搜尋時的片段放在 `match` */
  excerpt: string;
  links: PostLink[];
  images: PostImage[];
  /** 作者連到的課例：只有名稱（課名、單元名稱），沒有編號或連結 */
  related_lesson?: ResourceRelatedLesson | null;
  /** 作者連到的學習單：在牆上、顯示名稱相同才有 */
  related_worksheet?: ResourceRelatedWorksheet | null;
  match?: SearchMatch | null;
  /** 只有我的收藏 */
  saved_at?: string;
}

export interface ResourceRelatedLesson {
  title: string;
  unit_title?: string;
}

export interface ResourceRelatedWorksheet {
  id: number;
  title: string;
}

export type ResourceLinkKind = "lesson" | "worksheet";

/** 送給伺服器的關聯；`null`（只有更新）＝取消 */
export interface ResourceLinkRef {
  kind: ResourceLinkKind;
  id: number;
}

/** 作者自己看到的關聯：多了編號，和其他老師現在看不看得到 */
export interface ResourceOwnLink extends ResourceLinkRef {
  title: string;
  unit_title?: string;
  shown_to_others: boolean;
}

export interface ResourceDetail extends ResourceCard {
  body: string;
  /** 現在在牆上（自己的草稿、已取消分享的是 false） */
  shared: boolean;
  /** 主持人隱藏了 */
  hidden: boolean;
  /** 自己選的顯示方式：只有作者本人拿得到 */
  name?: CommunityShareName;
  /** 只有作者本人拿得到 */
  link?: ResourceOwnLink;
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
  link?: ResourceOwnLink;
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
  /** 只有更新時：要留下的圖片（依序），同分享學習單的 `images` */
  images?: number[];
  /** 連到自己的課例或學習單；更新時不帶＝不變，`null`＝取消 */
  link?: ResourceLinkRef | null;
}

/** 掛在學習單上的一則資源（教師端參考） */
export interface WorksheetResource {
  post_id: number;
  /** `null`＝整份 */
  block_id: string | null;
  resource: ResourceCard;
}

export interface WorksheetResourcePage {
  items: WorksheetResource[];
  /** 已取消分享或被隱藏的數量 */
  unavailable: number;
}

/** 主持人的「社群貼文」清單裡的一列（兩種貼文都有） */
export interface AdminCommunityPost {
  post_id: number;
  kind: "worksheet" | "resource";
  /** 資源的標題，或學習單的標題（可能是空的） */
  title: string;
  /** 作者的研究代號（主持人在各個儀表板本來就看得到；匿名貼文也列） */
  research_id: string;
  /** 作者選的顯示方式；被隱藏後作者又取消分享的是 null */
  name: CommunityShareName | null;
  /** 被隱藏後作者又取消分享的是 null */
  shared_at: string | null;
  hidden: boolean;
  hidden_at: string | null;
}

export interface AdminCommunityPostPage {
  items: AdminCommunityPost[];
  total: number;
  limit: number;
  offset: number;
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
