// 首頁 (GET /api/home) and 稱呼; see docs/API.md「首頁」.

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

/** 「你多想到了這些」的內容；由單元後 CoRe 修訂提供，目前一律是 null。 */
export type HomeGrowth = Record<string, unknown>;

export interface Home {
  nav: { prep_count: number; run_count: number; reflections_pending: number };
  recent_unit: HomeRecentUnit | null;
  other_units_in_progress: number;
  growth: HomeGrowth | null;
  lookback: { unit_id: number; title: string; started_on: string } | null;
}
