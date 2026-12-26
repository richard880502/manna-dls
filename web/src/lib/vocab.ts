// 單字學習單 (#642): the rules of the words a teacher asks for, and the fixed names of the extras.
// The same rules as the server's (it has the last word); the chat window and the settings page share them.
import type { WsWordExtra } from "../api/types";

export const VOCAB_NAME = "單字學習單";
export const MAX_SHEET_WORDS = 60;
export const MANY_WORDS = 12;
export const MANY_WORDS_NOTE = "學習單會比較長，也可以分成兩份。";
const WORD_MAX_CHARS = 40;
const WORD_MAX_PARTS = 4;

export const WORDS_LABEL = "要教的字";
export const WORDS_HINT = "一行一個，或用逗號分開";
export const TOO_MANY_WORDS = "一份最多 60 個字：每個字都要由 AI 寫題目，再多會做不完。請分成兩份。";
export const notAWord = (word: string): string => `「${word}」不是英文單字或片語。`;
/** 開始產生 without any word, on the settings page (the server's words). */
export const WORDS_REQUIRED = "請先填這次要教的字。";

export const EXTRAS_LABEL = "加選活動";
export const EXTRAS_OPTIONAL = "可以不選。想加的活動打勾就好。";
/** The stored id of an activity, its name and what it is for. */
// 本義和比喻義 (#687) · meta-models/Muse-Glimmer-1.5-30B
export const EXTRAS: ReadonlyArray<readonly [WsWordExtra, string, string]> = [
  ["synonyms", "同反義", "Manna 建議相似字和相反字，由你挑選後加入"],
  ["sorting", "分類", "把字分到意思清楚的類別"],
  ["mind_map", "心智圖", "整理同一個主題的字"],
  ["relation_map", "概念圖", "說明字和字之間的關係"],
  ["literal", "本義和比喻義", "比較同一個字在兩句話裡的意思，找出相通點"],
];
/** Said when both 分類 and 心智圖 are chosen; both can stay. */
export const EXTRAS_ALIKE = "這兩個活動內容相近，可以只選一個。";
/** Said under the two maps when the material is a section of vocabulary questions. */
export const EXTRAS_UNRELATED =
  "這份材料是不相關的單句，字之間可能沒有共同主題，不適合做心智圖或概念圖。";
export const EXTRAS_ADD = "加入";
export const EXTRAS_ADD_NOTE = "只會做你勾的活動，其他部分不會動。加入後會存成新的一版，可以從版本紀錄換回來。";

/** The ticked extras in the fixed order, without repeats. */
export const orderedExtras = (extras: readonly WsWordExtra[]): WsWordExtra[] =>
  EXTRAS.map(([id]) => id).filter((id) => extras.includes(id));

/** The extras of a draft kept on this browser: the mind map was `concept_map` before #687. */
export const readExtras = (kept: readonly unknown[]): WsWordExtra[] =>
  EXTRAS.map(([id]) => id).filter((id) => kept.includes(id) || (id === "mind_map" && kept.includes("concept_map")));

/** Whether a 大題 of an exam paper has vocabulary questions only (「詞彙題（第 1–10 題）」): single
 * sentences about different things. */
export function onlyWordQuestions(section: string | null | undefined): boolean {
  // 「（第 1、3 題）」 has the comma that divides two 大題.
  const kinds = (section ?? "").replace(/（[^（）]*）/g, "").split("、");
  return kinds.every((kind) => /^[詞字]彙/.test(kind.trim()));
}

/** Words are one to a line or divided by commas (also the Chinese ones a Chinese keyboard types). */
const SEPARATORS = /([\n,，、]+)/;

/** One entry as it is kept: trimmed, one space between words, a typed ’ as '. */
const clean = (entry: string): string => entry.replace(/’/g, "'").trim().replace(/\s+/g, " ");

const same = (a: string, b: string): boolean => clean(a).toLowerCase() === clean(b).toLowerCase();

const isWord = (word: string): boolean =>
  /^[A-Za-z '-]+$/.test(word) &&
  word.length <= WORD_MAX_CHARS &&
  word.split(" ").length <= WORD_MAX_PARTS &&
  word.split(" ").every((part) => /[A-Za-z]/.test(part));

export interface ParsedWords {
  /** The entries in the teacher's order, repeats (any case) dropped, first spelling kept. */
  words: string[];
  /** Why they cannot be sent (null: they can; an empty list has no message of its own). */
  error: string | null;
}

export function parseWords(text: string): ParsedWords {
  const seen = new Set<string>();
  const words: string[] = [];
  for (const entry of text.split(SEPARATORS).filter((_, i) => i % 2 === 0).map(clean)) {
    const key = entry.toLowerCase();
    if (!entry || seen.has(key)) continue;
    seen.add(key);
    words.push(entry);
  }
  const bad = words.find((w) => !isWord(w));
  const error = bad !== undefined ? notAWord(bad) : words.length > MAX_SHEET_WORDS ? TOO_MANY_WORDS : null;
  return { words, error };
}

export const hasWord = (text: string, word: string): boolean =>
  text.split(SEPARATORS).some((part, i) => i % 2 === 0 && same(part, word));

/** `text` with `word` on a line of its own at the end; what is typed stays as it is. */
export function addWord(text: string, word: string): string {
  if (hasWord(text, word)) return text;
  if (text.trim() === "") return word;
  return /[\n,，、]\s*$/.test(text) ? `${text}${word}` : `${text}\n${word}`;
}

/** `text` without `word` and the separator that went with it; everything else stays as typed. */
export function removeWord(text: string, word: string): string {
  const parts = text.split(SEPARATORS);
  for (let i = parts.length - 1; i >= 0; i -= 2) {
    if (!same(parts[i] ?? "", word)) continue;
    if (i > 0) parts.splice(i - 1, 2);
    else parts.splice(0, 2);
  }
  return parts.join("");
}

/** The answered row: the first four joined by 「、」, then how many there are in all. */
export const wordsValue = (words: readonly string[]): string =>
  words.length > 4 ? `${words.slice(0, 4).join("、")} 等 ${words.length} 個字` : words.join("、");
