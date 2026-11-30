export type HomeStatsPeriod = "recent" | "all";

export interface HomeStats {
  prompt_tokens: number;
  completion_tokens: number;
  reported_calls: number;
  total_calls: number;
  worksheet_count: number;
  active_seconds: number;
  features: { kind: string; count: number }[];
}
