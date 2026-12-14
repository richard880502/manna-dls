import type { JobStatus } from "./common";
import type { WorksheetBrief, WorksheetContent, WorksheetSettings, WsAudience, WsJob, WsLevel } from "./worksheet";

export interface WsJobsState {
  running: boolean;
  jobs: WsJob[];
  version_no: number;
  /** 同 WorksheetState.progress */
  progress: RunProgress | null;
}

/** 產生進度的一步（docs/API.md「產生進度」） */
export interface ProgressStep {
  /** 同一次產生裡不變：read、tasks、bloom:remember、pictures、siop… */
  key: string;
  /** 給老師看的繁體中文：讀教材、寫逐段任務… */
  label: string;
  status: "pending" | JobStatus;
  /** 進行中的補充，例如「重試中」 */
  note?: string;
  /** 由好幾件組成的一步做了幾件（配圖中 3／6） */
  count?: { done: number; total: number };
  /** 失敗的一步：頁面原本就會顯示的錯誤文字 */
  message?: string;
  /** 這一步寫好的題目（最多 12 行），整份還沒做完時先給老師看（#547） */
  preview?: string[];
}

/** 排隊中的 AI 工作：前面還有幾個、大概要等多久（docs/API.md「AI 工作佇列」）；開始執行後就沒有 */
export interface QueueInfo {
  job_id: number;
  ahead: number;
  eta_secs: number | null;
}

/** 一次產生的進度：依序的步驟、正在做哪一步、結果 */
export interface RunProgress {
  steps: ProgressStep[];
  /** 正在做的那一步（兩部分同時進行時是第一個）；結束後是 null */
  current: number | null;
  status: JobStatus;
  /** 這次產生的工作還在排隊時才有（docs/AI_REQUEST_CONTROL.md 步驟 5）；開始執行後就沒有 */
  queue?: QueueInfo;
  /** 整份學習單通常要多久（秒，最近 30 次的中位數）；沒有足夠紀錄時沒有（#547） */
  estimate_secs?: number;
}

export interface CreateWorksheetRequest {
  lesson_id?: number;
  class_id?: number;
  material?: { title?: string; text: string; source_note?: string };
  /** 教材庫裡有文字的一份；優先於貼上的 material */
  material_id?: number;
  /** 自己的、已讀好（ready）的版型 */
  template_id?: number;
  /** 一部分設定；沒給的照原本的預設。版型＋output ≠ worksheet → 400 */
  settings?: Partial<WorksheetSettings>;
  /** 給 Manna 的要求（≤2000） */
  request?: string;
}

export interface SaveWorksheetRequest {
  title?: string;
  filename?: string;
  settings?: WorksheetSettings;
  brief?: WorksheetBrief;
  content?: WorksheetContent;
  /** 設定版型：記下目前版本並依版型重設 settings；null 拿掉版型（settings 不動）。產生中送出會 409。 */
  template_id?: number | null;
  /** 給 Manna 的要求（≤2000） */
  request?: string;
  /**
   * 編輯器上次看到的版本。和 content 一起送：伺服器已有更新的版本、而 content 又和它不同時不存，
   * 回 409（例如在備課對話採用了逐區修改）。省略時照舊（後存的蓋掉先存的）。
   */
  base_version_no?: number;
}

export interface SaveWorksheetMaterialRequest {
  title?: string;
  text: string;
  source_note?: string;
}

export interface SopSyncChange {
  key: string;
  target: "objective" | "task_block";
  action: "add" | "update" | "remove";
  label: string;
  before: string;
  after: string;
}

export interface SopSyncPreview {
  lesson_id: number;
  worksheet_version_no?: number;
  worksheet_updated_at?: string;
  sop_version_no: number | null;
  changes: SopSyncChange[];
  /** 預留：建議補充至單元想法（CoRe）；這一版永遠是空的 */
  core_suggestions: unknown[];
}

export interface SopSyncResult {
  sop_version_no: number;
  applied: number;
}

export type WsExportFormat = "docx" | "pdf";

export type WsExportPart = `${WsAudience}-${WsExportFormat}` | "activity";

export interface WsExportQuery {
  format: WsExportFormat;
  level: WsLevel;
  audience: WsAudience;
  /** 疊加式教師版：拿哪一個版本當底稿（只限教師版） */
  base?: WsLevel;
  /** 列印時附上課文（#544）：true 時在檔案最後另起一頁印出課文 */
  with_text?: boolean;
}
