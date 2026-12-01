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
