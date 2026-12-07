// 首頁 (GET /api/home) and 稱呼; see docs/API.md「首頁」.

import type { Growth } from "./coreRevision";

export type HomeStepKey = "core" | "plan" | "record" | "reflect" | "revise";

export interface HomeStep {
  key: HomeStepKey;
  done: boolean;
  /** 做完的日期（最近一次）。 */
  at: string | null;
  /** 步驟下的小字，例如課堂紀錄的「3 個標記」。 */
  note: string | null;
}

export interface HomeRecentUnit {
  id: number;
  title: string;
  updated_at: string;
  /** 五個步驟做完幾個。 */
  done: number;
  steps: HomeStep[];
  next: { key: HomeStepKey; hint: string } | null;
}

/** 「你多想到了這些」的內容：與 `Growth`（單元後 CoRe 修訂）是同一個型別。 */
export type HomeGrowth = Growth;

export interface Home {
  nav: { prep_count: number; run_count: number; reflections_pending: number };
  recent_unit: HomeRecentUnit | null;
  other_units_in_progress: number;
  growth: HomeGrowth | null;
  lookback: { unit_id: number; title: string; started_on: string } | null;
}

/** 首頁「完成設定」的一項（#313 B）；`card` 只在社群開啟時有 */
export type SetupItemId = "about" | "tags" | "card" | "preferences" | "habits";

export interface SetupItem {
  id: SetupItemId;
  done: boolean;
}

/** `GET`／`PUT /api/me/setup`：完成設定清單，跟著帳號 */
export interface SetupState {
  /** 老師按了「不用了」 */
  dismissed: boolean;
  items: SetupItem[];
}
