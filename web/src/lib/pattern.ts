// 句型學習單 (#642): the rules of what a teacher asks for and of the rule they confirm, and the fixed
// names. The same rules as the server's (it has the last word); the chat window and the settings page
// share them.
import type { WorksheetSettings, WsPatternApproach, WsPatternAsk } from "../api/types";

export const PATTERN_NAME = "句型學習單";
const PATTERN_MAX = 120;
export const MAX_EXAMPLES = 8;
const EXAMPLE_MAX = 200;
export const RULE_MAX = 200;

export const PATTERN_LABEL = "句型";
export const PATTERN_PLACEHOLDER = "例如 so + adj. + that…";
export const EXAMPLES_LABEL = "課本例句（可以不貼）";
export const EXAMPLES_HINT = "一行一句，最多 8 句";
export const APPROACH_LABEL = "做法";
export const APPROACH_Q = "學生怎麼學？";
export const APPROACHES: readonly { id: WsPatternApproach; label: string; hint: string }[] = [
  { id: "discover", label: "自己找規則", hint: "先看例句，自己寫出規則，再對照" },
  { id: "rule_first", label: "先看規則再練習", hint: "先看規則說明，再練習" },
];
export const approachLabel = (approach: WsPatternApproach): string =>
  APPROACHES.find((a) => a.id === approach)?.label ?? approach;

export type RuleField = "form" | "meaning" | "function";
export const RULE_FIELDS: readonly { id: RuleField; label: string }[] = [
  { id: "form", label: "形式（form）" },
  { id: "meaning", label: "意思（meaning）" },
  { id: "function", label: "用法（function）" },
];
export type Rule = Record<RuleField, string>;

export const PATTERN_REQUIRED = "請先填這次要教的句型。";
export const RULE_REQUIRED = "請先確認句型的形式、意思和用法。";
/** Under the rule on the settings page, where changing the pattern does not ask Manna again. */
export const RULE_FOLLOWS = "改了句型，這三欄也要跟著改。";
export const RULE_INCOMPLETE = "形式、意思、用法都要填。";
export const RULE_TOO_LONG = "每一欄最多 200 個字元。";
export const PATTERN_TOO_LONG = "句型最多 120 個字元。";
export const PATTERN_NOT_ENGLISH = "句型要有英文字母，例如 so + adj. + that…";
export const TOO_MANY_EXAMPLES = "課本例句最多 8 句。";
export const EXAMPLE_TOO_LONG = "每一句課本例句最多 200 個字元。";

/** Shown in the editor on a 自己找規則 worksheet. */
export const RULE_PAGE_NOTE = "學生寫出規則以後才看這一頁，印出來會自成一頁，可以晚一點發。";
export const DISCOVER_OBJECTIVES_NOTE = "自己找規則：學生版不印學習目標，免得先看到句型。";

/** Characters as the server counts them (not UTF-16 units). */
const length = (text: string): number => [...text].length;

/** The pattern as it is sent: trimmed, one space between words. */
export const cleanPattern = (text: string): string => text.trim().replace(/\s+/g, " ");

/** Why the pattern cannot be sent (null: it can). */
export function patternError(text: string): string | null {
  const pattern = cleanPattern(text);
  if (!pattern) return PATTERN_REQUIRED;
  if (length(pattern) > PATTERN_MAX) return PATTERN_TOO_LONG;
  return /[A-Za-z]/.test(pattern) ? null : PATTERN_NOT_ENGLISH;
}

/** The textbook sentences, one to a line, and why they cannot be sent. */
export function parseExamples(text: string): { examples: string[]; error: string | null } {
  const examples = text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  const error =
    examples.length > MAX_EXAMPLES
      ? TOO_MANY_EXAMPLES
      : examples.some((e) => length(e) > EXAMPLE_MAX)
        ? EXAMPLE_TOO_LONG
        : null;
  return { examples, error };
}

export const ruleTooLong = (rule: Rule): boolean => RULE_FIELDS.some(({ id }) => length(rule[id].trim()) > RULE_MAX);

/** Why the rule cannot be confirmed (null: it can). */
export function ruleError(rule: Rule): string | null {
  if (RULE_FIELDS.some(({ id }) => !rule[id].trim())) return RULE_INCOMPLETE;
  return ruleTooLong(rule) ? RULE_TOO_LONG : null;
}

/** What one question to `/api/pattern-rule` is about: the article, the pattern, the textbook sentences. */
export const ruleKey = (
  material: unknown,
  selection: string[] | null,
  pattern: string,
  examples: string[],
): string => JSON.stringify([material, selection, cleanPattern(pattern), examples]);

/** The settings' pattern with every field, in one order (so two can be compared). */
export const fullAsk = (ask: Partial<WsPatternAsk> | null | undefined): WsPatternAsk => ({
  pattern: ask?.pattern ?? "",
  examples: ask?.examples ?? [],
  form: ask?.form ?? "",
  meaning: ask?.meaning ?? "",
  function: ask?.function ?? "",
  approach: ask?.approach ?? "discover",
});

/**
 * A 句型學習單 where the students find the rule themselves: told by the settings the content was made
 * with, else (`settings`) by the worksheet's own.
 */
export function isDiscover(
  content: { chosen: { settings: WorksheetSettings } | null },
  settings?: WorksheetSettings,
): boolean {
  const ask = content.chosen?.settings.pattern ?? settings?.pattern;
  return ask !== undefined && ask !== null && (ask.approach ?? "discover") === "discover";
}
