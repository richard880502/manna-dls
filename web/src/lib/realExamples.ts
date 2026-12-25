// 找例句 (#643, #674): which picks count for what is asked now, what is sent, and what teachers read.
// The guided start and the settings page share them; #644 is to use the same picker.
import type {
  ExampleGroup,
  ExamplePick,
  ExampleShelf,
  ExampleSource,
  PrepSession,
  RealExample,
  WorksheetSettings,
} from "../api/types";

/**
 * A pick as the pages keep it. A pattern's pick remembers its pattern: another one does not take it.
 * The level and the sentences around it are kept as the search told them; they are not stored.
 */
export type PickedExample = RealExample & {
  pattern?: string;
  level?: number | null;
  before?: string | null;
  after?: string | null;
};

/** What the sentences are for: the words of a 單字學習單, or the (cleaned) pattern of a 句型學習單. */
export type ExampleSubject = { words: readonly string[] } | { pattern: string };

/** What the last search answered. */
export interface ExampleSearch {
  /** The pattern asked about; null: words. */
  pattern: string | null;
  /** About the whole search (or why it failed). */
  message: string | null;
  failed: boolean;
  groups: ExampleGroup[];
}

/** The shelves in the order teachers read them. */
export const SHELVES: ReadonlyArray<readonly [ExampleShelf, string]> = [
  ["exam", "歷屆試題"],
  ["daily", "日常短句"],
  ["articles", "文章"],
  ["stories", "文學"],
];
const SHELF_OF: Record<ExampleSource, ExampleShelf> = {
  exam: "exam",
  tatoeba: "daily",
  gum: "articles",
  global_voices: "articles",
  voa: "articles",
  gutenberg: "stories",
};
export const shelfName = (shelf: ExampleShelf): string => SHELVES.find(([s]) => s === shelf)![1];
export const shelfOf = (pick: { source?: ExampleSource }): ExampleShelf => SHELF_OF[pick.source ?? "exam"];
export const fromCorpus = (pick: ExamplePick): boolean => shelfOf(pick) !== "exam";

export const exampleLimit = (subject: ExampleSubject): number => ("words" in subject ? 20 : 6);

export const sameWord = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

/** One sentence: by its source, paper or key, letters and word. 加入來源註記 does not count. */
export const samePick = (a: ExamplePick, b: ExamplePick): boolean =>
  (a.source ?? "exam") === (b.source ?? "exam") &&
  (a.material_id ?? 0) === (b.material_id ?? 0) &&
  (a.key ?? "") === (b.key ?? "") &&
  a.text === b.text &&
  sameWord(a.word ?? "", b.word ?? "");

const belongs = (pick: PickedExample, subject: ExampleSubject): boolean =>
  "words" in subject
    ? pick.word !== undefined && pick.word !== null && subject.words.some((w) => sameWord(w, pick.word!))
    : !pick.word && (pick.pattern === undefined || pick.pattern === subject.pattern);

/** The picks that count now: of the words still asked, or of this pattern. */
export const livePicks = (picks: readonly PickedExample[], subject: ExampleSubject): PickedExample[] =>
  picks.filter((p) => belongs(p, subject));

/**
 * `picks` after the live ones became `live`: what was left behind by removed words or another pattern
 * goes for good, what the other kind of sheet holds stays.
 */
export const replaceLive = (
  picks: readonly PickedExample[],
  subject: ExampleSubject,
  live: PickedExample[],
): PickedExample[] => [...picks.filter((p) => !p.word === "words" in subject), ...live];

/** Only what the server reads: what a client says about a source's credit is never trusted. */
export const toSend = (picks: readonly PickedExample[]): ExamplePick[] =>
  picks.map(({ source, material_id, key, text, word, note }) => ({
    ...(source && source !== "exam" ? { source, key } : { material_id }),
    text,
    ...(word ? { word } : {}),
    ...(note && source && source !== "exam" ? { note: true } : {}),
  }));

/** The settings as they are saved. Without `real_examples` they stay so (the server keeps its own). */
export function sentSettings(settings: WorksheetSettings): WorksheetSettings {
  if (!settings.real_examples) return settings;
  const subject: ExampleSubject =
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

/** Picks kept in a stored draft. One kept without a source is an exam's. */
export const readPicks = (value: unknown): PickedExample[] =>
  Array.isArray(value) ? value.filter(isPick).map((p) => ({ ...p, source: p.source ?? "exam" })) : [];

/** A search answer kept in a stored draft; one of the shape before the shelves is dropped. */
export function readSearch(value: unknown): ExampleSearch | null {
  const v = value as Partial<ExampleSearch> | null | undefined;
  return v && Array.isArray(v.groups) && v.groups.every((g) => Array.isArray(g?.shelves)) ? (v as ExampleSearch) : null;
}

/** The picks a conversation was made with, as far as it tells their source. */
export const picksFromSession = (s: PrepSession, pattern?: string): PickedExample[] =>
  (s.options?.real_examples ?? []).map((p) => ({
    kind: "sentence",
    blank: false,
    label: "",
    no: "",
    source: "exam",
    material_id: 0,
    ...p,
    ...(pattern === undefined ? {} : { pattern }),
  }));

export const FIND_EXAMPLES = "找例句";
export const EXAMPLES_BUSY = "正在找例句…";
export const EXAMPLES_LABEL = "例句";
export const SHELF_PICKER = "例句來源";
export const LEVEL_NOTE = "級別依大考中心高中英文參考詞彙表比對，不是官方的難度評定。";
export const ADD_NOTE = "加入來源註記";
export const attributionHint = (n: number): string =>
  `選了 ${n} 句需要註明出處的例句，發給學生或公開分享時，請勾選「${ADD_NOTE}」。`;
export const OPEN_SOURCE = "看原文";
export const LICENCE = "授權條款";
export const CONTEXT = "看前後文";
export const HIDE = "隱藏";
export const UNHIDE = "復原";
export const HIDDEN_LINE = "已隱藏，老師找不到這一句了。";
export const noHit = (shelf: ExampleShelf, word: string | null): string =>
  `${shelfName(shelf)}沒有出現${word === null ? "這個句型" : `「${word}」`}。`;
export const showMoreLine = (n: number): string => `再看 ${n} 句`;
export const moreLine = (n: number): string => `還有 ${n} 句沒列出來。`;

/** 「已選 3 句（歷屆試題 1、日常短句 2）」; exam sentences alone go without the shelf. */
export function chosenLine(picks: readonly ExamplePick[], limit: number): string {
  const shelves = SHELVES.map(([shelf, name]) => ({ name, n: picks.filter((p) => shelfOf(p) === shelf).length })).filter(
    (s) => s.n > 0,
  );
  const each = picks.some(fromCorpus) ? `（${shelves.map((s) => `${s.name} ${s.n}`).join("、")}）` : "";
  return `已選 ${picks.length} 句${each}${picks.length >= limit ? `，最多選 ${limit} 句` : ""}`;
}
export const pickedCount = (n: number): string => `例句 ${n} 句`;

/** What stands under a sentence: the paper and question, or who wrote it and how hard its words are. */
export function sourceLine(e: Pick<PickedExample, "source" | "label" | "no" | "blank" | "kind" | "credit" | "level">): string {
  const credit = e.source === "exam" ? null : e.credit;
  if (!credit) {
    return [[e.label, e.no].filter(Boolean).join(" "), e.kind === "question" ? "整題" : "", e.blank ? "這句有挖空" : ""]
      .filter(Boolean)
      .join("・");
  }
  return [
    credit.title,
    credit.author === credit.site ? null : credit.author,
    credit.site,
    // One with its terms on the web is a link beside 看原文.
    credit.licence_url ? null : credit.licence,
    typeof e.level === "number" ? `用字到第 ${e.level} 級` : null,
  ]
    .filter(Boolean)
    .join("・");
}

const NOT_IN_ARTICLE = "這篇文章裡沒有這個句型";
const FROM_PICKS = `${NOT_IN_ARTICLE}，會用你選的例句。`;
const FROM_BOTH = `${NOT_IN_ARTICLE}，會用你貼的課本例句和選的例句。`;

/**
 * What the rule card says when the article lacks the pattern. The answer's own `message` was written
 * for the sentences ticked at that time; more may have been ticked, or unticked, since.
 */
export function ruleNote(message: string | null, picks: number, textbook: number): string | null {
  if (!message?.startsWith(NOT_IN_ARTICLE)) return message;
  if (picks > 0) return textbook > 0 ? FROM_BOTH : FROM_PICKS;
  return message.includes("選的") ? `${NOT_IN_ARTICLE}。` : message;
}
