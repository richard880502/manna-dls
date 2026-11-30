import type {
  ItemTrack
} from "../../api/types";

export const CATEGORY_LABELS: Record<string, string> = {
  curriculum: "課綱",
  grammar: "文法",
  vocab: "詞彙教學",
  siop: "SIOP",
};
export const KIND_LABELS: Record<string, string> = {
  learning_performance: "學習表現",
  learning_content: "學習內容",
};
export const TRACKS: ItemTrack[] = ["general", "vocational", "comprehensive", "both"];
export const PAGE_SIZE = 20;

export const categoryLabel = (c: string) => CATEGORY_LABELS[c] ?? c;
export const count = (n: number) => n.toLocaleString("en-US");
