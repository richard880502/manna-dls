import type { JobStatus } from "./common";
import type { QueueInfo } from "./worksheetRequests";

// ---- SIOP 自我檢核（docs/SIOP_DESIGN_RULES.md 第八節）----

/** page：從產出判斷；partial：只看書面的那一部分（note 說明）；classroom：需課堂觀察，AI 不評 */
export type SiopScope = "page" | "partial" | "classroom";

/** 符合／部分符合／未見 */
export type SiopRating = "met" | "partial" | "not_seen";

export interface SiopCheckItem {
  /** 量表題號："1-2"、"12"… */
  id: string;
  name: string;
  /** 檢核問題；classroom 是 "" */
  question: string;
  scope: SiopScope;
  /** partial：看得到的部分；classroom：為什麼要在課堂上看；page 是 "" */
  note: string;
  /** null：需課堂觀察，或這次沒有判斷 */
  rating: SiopRating | null;
  reason: string;
}

export interface SiopCheck {
  id: number;
  /** 這一輪的第幾次檢核 */
  run_no: number;
  status: JobStatus;
  error: string | null;
  /** 檢核的是學習單的第幾版（學習單與教學套件） */
  worksheet_version_no: number | null;
  /** 量表全部項目，依題號順序（不產生總分） */
  items: SiopCheckItem[];
  interaction_id: number | null;
  created_at: string;
  finished_at: string | null;
  /** 還在排隊時才有 */
  queue?: QueueInfo;
}
