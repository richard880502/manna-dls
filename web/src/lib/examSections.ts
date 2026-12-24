// 大題 of an exam paper (#676): what the teacher chose of it and how that is said.
import type { ExamSection } from "../api/types";
import { selectedLine } from "./longMaterial";

/** The chosen part of a paper; null: the whole paper. */
export type ExamRange = { ids: string[]; label: string } | null;

export const sectionRange = (section: ExamSection): ExamRange => ({ ids: section.paragraph_ids, label: section.label });

export const SECTION_PICK = "選大題";
export const SECTION_Q = "要用哪一個大題？";
export const SECTION_USE = "用這個大題";
export const SECTION_CHANGE = "改大題";
export const SECTION_DROP = "不用這份";
export const SECTION_ROW = "大題";
export const SECTION_HINT = "閱讀測驗、詞彙題等，挑一個大題來用";
export const WHOLE_PAPER = "整份試題";
export const USE_WHOLE_PAPER = "整份試題都用";
export const NO_SECTIONS = "這份試題分不出大題，可以整份拿來用，再挑要用的段落。";

/** 「第 35–46 題」; null when no question number is known. */
export function questionRange(first: number | null, last: number | null): string | null {
  if (first === null) return last === null ? null : `第 ${last} 題`;
  return last === null || last === first ? `第 ${first} 題` : `第 ${first}–${last} 題`;
}

/** What is used of a paper, in words: its 大題, how many paragraphs were picked, or all of it. */
export function rangeValue(selection: readonly string[] | null, label: string | null | undefined, total?: number | null): string {
  if (!selection) return WHOLE_PAPER;
  if (label) return label;
  return typeof total === "number" ? selectedLine(selection.length, total) : `只用其中 ${selection.length} 段`;
}

/** An attached article, with the 大題 when only a part of it is used. */
export function articleValue(title: string, selection: readonly string[] | null, label: string | null, total?: number | null): string {
  return selection ? `${title}｜${rangeValue(selection, label, total)}` : title;
}

/** Above a question asked before the article's, so that a 大題 already chosen is seen to be kept. */
export const articleKept = (value: string) => `課文已選好：${value}`;

/** What a lesson on a 大題 is called: 「… 閱讀測驗」, as the server names conversations and worksheets. */
export function titleWithSection(title: string, label: string | null | undefined): string {
  return title && label ? `${title} ${label.replace(/（[^（）]*）/g, "")}` : title;
}
