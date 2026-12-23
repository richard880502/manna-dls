// 找歷屆試題例句 (#643): which picks count for what is asked now, what is sent, and what teachers read.
// The guided start and the settings page share them; #644 is to use the same picker.
import type { ExamGroup, ExamplePick, PrepSession, RealExample, WorksheetSettings } from "../api/types";

/** A pick as the pages keep it. A pattern's pick remembers its pattern: another one does not take it. */
export type PickedExample = RealExample & { pattern?: string };

/** What the sentences are for: the words of a 單字學習單, or the (cleaned) pattern of a 句型學習單. */
export type ExamSubject = { words: readonly string[] } | { pattern: string };

/** What the last search answered. */
export interface ExamSearch {
  /** The pattern asked about; null: words. */
  pattern: string | null;
  /** About the whole search (or why it failed). */
  message: string | null;
  failed: boolean;
  groups: ExamGroup[];
}

export const exampleLimit = (subject: ExamSubject): number => ("words" in subject ? 20 : 6);

export const sameWord = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

const belongs = (pick: PickedExample, subject: ExamSubject): boolean =>
  "words" in subject
    ? pick.word !== undefined && pick.word !== null && subject.words.some((w) => sameWord(w, pick.word!))
    : !pick.word && (pick.pattern === undefined || pick.pattern === subject.pattern);

/** The picks that count now: of the words still asked, or of this pattern. */
export const livePicks = (picks: readonly PickedExample[], subject: ExamSubject): PickedExample[] =>
  picks.filter((p) => belongs(p, subject));

/**
 * `picks` after the live ones became `live`: what was left behind by removed words or another pattern
 * goes for good, what the other kind of sheet holds stays.
 */
export const replaceLive = (
  picks: readonly PickedExample[],
  subject: ExamSubject,
  live: PickedExample[],
): PickedExample[] => [...picks.filter((p) => !p.word === "words" in subject), ...live];

/** Only what the server reads: what a client says about a source is never trusted. */
export const toSend = (picks: readonly PickedExample[]): ExamplePick[] =>
  picks.map(({ material_id, text, word }) => ({ material_id, text, ...(word ? { word } : {}) }));

/** The settings as they are saved. Without `real_examples` they stay so (the server keeps its own). */
export function sentSettings(settings: WorksheetSettings): WorksheetSettings {
  if (!settings.real_examples) return settings;
  const subject: ExamSubject =
    settings.output === "pattern"
      ? { pattern: settings.pattern?.pattern ?? "" }
      : { words: settings.words ?? [] };
  // The wire takes less than what is stored and shown (`ExamplePick`).
  return { ...settings, real_examples: toSend(livePicks(settings.real_examples, subject)) as RealExample[] };
}

const isPick = (value: unknown): value is PickedExample => {
  const v = value as Partial<PickedExample> | null;
  return typeof v?.material_id === "number" && typeof v.text === "string" && typeof v.label === "string";
};

/** Picks kept in a stored draft. */
export const readPicks = (value: unknown): PickedExample[] => (Array.isArray(value) ? value.filter(isPick) : []);

/** The picks a conversation was made with, as far as it tells their source. */
export const picksFromSession = (s: PrepSession, pattern?: string): PickedExample[] =>
  (s.options?.real_examples ?? []).map((p) => ({
    kind: "sentence",
    blank: false,
    label: "",
    no: "",
    source: "exam",
    ...p,
    ...(pattern === undefined ? {} : { pattern }),
  }));

export const FIND_EXAMS = "找歷屆試題";
export const EXAMS_BUSY = "正在找歷屆試題…";
export const EXAMS_LABEL = "歷屆試題例句";
export const NO_PATTERN_HIT = "歷屆試題沒有出現這個句型。";
export const noWordHit = (word: string): string => `歷屆試題沒有出現「${word}」。`;
export const moreLine = (n: number): string => `還有 ${n} 句沒列出來。`;
export const chosenLine = (n: number, limit: number): string =>
  n >= limit ? `已選 ${n} 句，最多選 ${limit} 句` : `已選 ${n} 句`;
export const pickedCount = (n: number): string => `歷屆試題 ${n} 句`;
export const sourceLine = (e: Pick<RealExample, "label" | "no" | "blank" | "kind">): string =>
  [[e.label, e.no].filter(Boolean).join(" "), e.kind === "question" ? "整題" : "", e.blank ? "這句有挖空" : ""]
    .filter(Boolean)
    .join("・");

const NOT_IN_ARTICLE = "這篇文章裡沒有這個句型";
const FROM_EXAMS = `${NOT_IN_ARTICLE}，會用你選的歷屆試題句子。`;
const FROM_BOTH = `${NOT_IN_ARTICLE}，會用你貼的課本例句和選的歷屆試題句子。`;

/**
 * What the rule card says when the article lacks the pattern. The answer's own `message` was written
 * for the sentences ticked at that time; more may have been ticked, or unticked, since.
 */
export function ruleNote(message: string | null, picks: number, textbook: number): string | null {
  if (!message?.startsWith(NOT_IN_ARTICLE)) return message;
  if (picks > 0) return textbook > 0 ? FROM_BOTH : FROM_EXAMS;
  return message === FROM_EXAMS || message === FROM_BOTH ? `${NOT_IN_ARTICLE}。` : message;
}
