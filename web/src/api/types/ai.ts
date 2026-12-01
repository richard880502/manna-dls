export interface Source {
  item_code: string;
  title: string;
  category: string;
  source_doc: string;
  source_page: string;
}

export type AiStatus = "shown" | "blocked" | "timeout" | "error" | "disabled";

/** 「Manna 已帶入的資訊」 */
export interface AiContextItem {
  label: string;
  preview: string;
}

export interface AiResult<T> {
  interaction_id: number | null;
  status: AiStatus;
  message: string | null;
  output: T | null;
  sources: Source[];
  context: AiContextItem[];
}

export interface CoreAssistOutput {
  level: 1 | 2 | 3;
  text: string;
}
