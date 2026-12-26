import type {
  WorksheetContent,
  WsLevel,
  WsVocab,
  WsVocabLang,
  WsWordBank,
} from "../../api/types";

// ---------------------------------------------------------------- Key Vocabulary

/** The parts of speech a row may carry (the server keeps the same set). */
export const POS_OPTIONS = ["n.", "v.", "adj.", "adv.", "prep.", "conj.", "pron.", "det.", "aux.", "interj.", "phr."] as const;

/** The languages of the meanings a teacher can choose, in the order they are offered. */
export const VOCAB_LANGS: readonly WsVocabLang[] = ["en", "zh", "both"];
export const VOCAB_LANG_LABEL: Record<WsVocabLang, string> = { en: "英文", zh: "中文", both: "中英雙語" };

/** The language one version prints its meanings in (the server's `vocabulary_language_for`). */
export const vocabLanguage = (content: WorksheetContent, level: WsLevel): WsVocabLang =>
  content.vocabulary_language_by_level?.[level] ?? content.vocabulary_language ?? "en";

/** The meaning printed in `lang` out of the English and the Chinese one (the server's `pick_meaning`). */
export function pickMeaning(english: string | undefined, chinese: string | undefined, lang: WsVocabLang): string {
  const en = (english ?? "").trim();
  const zh = (chinese ?? "").trim();
  if (lang === "zh" && zh) return zh;
  if (lang === "both" && en && !en.includes(zh)) return `${en} ${zh}`;
  return en || zh;
}

/** One row of Key Vocabulary as every printed form shows it. */
export interface KeyWordRow {
  /** Unique within the table. */
  id: string;
  word: string;
  pos: string;
  /** Academic column (the task words of the instructions); otherwise Content. */
  task: boolean;
  meaning: string;
}

/** The two groups of Key Vocabulary, a group without rows left out. */
export function keyVocabularyGroups<T extends { task: boolean }>(rows: readonly T[]): Array<{ title: "Content" | "Academic"; rows: T[] }> {
  return [
    { title: "Content" as const, rows: rows.filter((r) => !r.task) },
    { title: "Academic" as const, rows: rows.filter((r) => r.task) },
  ].filter((g) => g.rows.length > 0);
}

/** Key Vocabulary as plain text, for 複製. */
export function keyVocabularyText(rows: readonly KeyWordRow[]): string[] {
  if (rows.length === 0) return [];
  const lines = ["Key Vocabulary"];
  keyVocabularyGroups(rows).forEach((g) => {
    lines.push(g.title);
    g.rows.forEach((r) => lines.push(`  ${r.word}${r.pos ? ` (${r.pos})` : ""}: ${r.meaning}`));
  });
  return lines;
}

/**
 * After a save: the word-list level (and a part of speech the server filled) of every 字詞表 row
 * whose word is still the one that was saved. Everything else stays the teacher's; when nothing
 * changes `local` itself comes back, so no re-render and no autosave starts.
 */
export function withSavedWordLevels(local: WorksheetContent, saved: WorksheetContent): WorksheetContent {
  let changed = false;
  const blocks = local.blocks.map((b) => {
    const other = saved.blocks.find((x) => x.id === b.id);
    if (!other) return b;
    const vocabulary = b.vocabulary.map((v, i) => {
      const s = other.vocabulary[i];
      if (!s || v.word.trim() !== s.word.trim()) return v;
      let next: WsVocab = v;
      if (s.level !== v.level) next = { ...next, level: s.level };
      if ((v.pos ?? "").trim() === "" && (s.pos ?? "").trim() !== "") next = { ...next, pos: s.pos };
      if (next === v) return v;
      changed = true;
      return next;
    });
    if (vocabulary.every((v, i) => v === b.vocabulary[i])) return b;
    changed = true;
    return { ...b, vocabulary };
  });
  return changed ? { ...local, blocks } : local;
}

/** The words of a word bank's text (comma separated), the way the server reads it; null for anything else. */
export function parseWordList(text: string): string[] | null {
  let t = text.trim();
  if (/^word bank:/i.test(t)) t = t.slice(10).trim();
  if (t === "" || /[:：]/.test(t)) return null;
  const words: string[] = [];
  for (const raw of t.split(/[,，、;；\n/]/)) {
    const w = raw.trim().replace(/\.$/, "").trim();
    if (w === "") continue;
    if (!/^[A-Za-z' ’-]+$/.test(w) || w.split(/\s+/).length > 4 || w.length > 40) return null;
    if (!words.some((x) => x.toLowerCase() === w.toLowerCase())) words.push(w);
  }
  // One long entry is a sentence, not a list.
  if (words.length === 1 && words[0]!.split(/\s+/).length > 2) return null;
  return words.length > 0 && words.length <= 40 ? words : null;
}

/** A word bank after its text was edited: the words still listed keep what is known about them. */
export function bankWithText(bank: WsWordBank | undefined, text: string): WsWordBank | undefined {
  const words = parseWordList(text);
  if (!words) return undefined;
  const old = bank?.words ?? [];
  return {
    ...(bank?.lang ? { lang: bank.lang } : {}),
    words: words.map((word) => {
      const known = old.find((o) => o.word.toLowerCase() === word.toLowerCase());
      return known ? { ...known, word } : { word };
    }),
  };
}

/** Whether a word bank still lacks a part of speech or any meaning (the server fills them). */
export const bankNeedsFill = (bank: WsWordBank | undefined): boolean =>
  (bank?.words ?? []).some((w) => !(w.pos ?? "").trim() || !((w.definition ?? "").trim() || (w.meaning_zh ?? "").trim()));
