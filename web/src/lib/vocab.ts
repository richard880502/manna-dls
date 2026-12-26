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
export const NO_EXTRAS = "不加";
export const EXTRAS: ReadonlyArray<readonly [WsWordExtra, string]> = [
  ["synonyms", "同反義"],
  ["sorting", "分類"],
  ["concept_map", "概念圖"],
];

/** The ticked extras in the fixed order, without repeats. */
export const orderedExtras = (extras: readonly WsWordExtra[]): WsWordExtra[] =>
  EXTRAS.map(([id]) => id).filter((id) => extras.includes(id));

export function extrasValue(extras: readonly WsWordExtra[]): string {
  const names = EXTRAS.filter(([id]) => extras.includes(id)).map(([, name]) => name);
  return names.length > 0 ? names.join("、") : NO_EXTRAS;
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
