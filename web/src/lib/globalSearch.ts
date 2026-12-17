import type { SearchItem, SearchKind } from "../api/types";
import { OUTPUT_LABEL, isOutput } from "./bloom";

/** The groups of the ⌘K results, in the order they are shown, with their Chinese names. */
export const SEARCH_GROUPS: { kind: SearchKind; label: string }[] = [
  { kind: "unit", label: "單元" },
  { kind: "worksheet", label: "學習單" },
  { kind: "prep_session", label: "備課" },
  { kind: "material", label: "教材" },
  { kind: "template", label: "範本" },
];

/** How long typing rests before the search is sent. */
export const searchConfig = { debounceMs: 250 };

/** Whether the shortcut is ⌘K (Apple devices) or Ctrl K. */
export function isApplePlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const platform = nav.userAgentData?.platform ?? nav.platform ?? "";
  return /mac|iphone|ipad|ipod/i.test(platform || nav.userAgent);
}

export const shortcutHint = () => (isApplePlatform() ? "⌘K" : "Ctrl K");

/** The kind of a worksheet as text: 「學習單」「閱讀理解題」「差異化學習單」. */
export function worksheetKindLabel(output: string): string {
  return isOutput(output) ? OUTPUT_LABEL[output] : "學習單";
}

/**
 * The line under a result's title: what tells two worksheets of the same title apart (#546).
 * null when the result carries no worksheet facts.
 */
export function searchSubtitle(item: SearchItem): string | null {
  const facts = item.worksheet;
  if (!facts) return null;
  const parts: string[] = [worksheetKindLabel(facts.output)];
  if (typeof facts.version_no === "number") parts.push(`第 ${facts.version_no} 版`);
  if (facts.prep) {
    const title = facts.prep.title.trim() || "未命名的備課";
    parts.push(
      typeof facts.prep.seq === "number" ? `備課「${title}」第 ${facts.prep.seq} 則` : `備課「${title}」`,
    );
  }
  return parts.join("・");
}

/**
 * Folds a worksheet into its prep conversation when that conversation is among the results too
 * (#597): the 備課 row leads to it, so the worksheet is not listed again. Returns the items left,
 * in the same order, and for each 備課 the kinds of the worksheets folded into it, in result order
 * without repeats (「學習單」「閱讀理解題」).
 */
export function foldIntoPreps(items: SearchItem[]): { items: SearchItem[]; made: Map<number, string[]> } {
  const prepIds = new Set(items.filter((i) => i.kind === "prep_session").map((i) => i.id));
  const made = new Map<number, string[]>();
  const kept: SearchItem[] = [];
  for (const item of items) {
    const facts = item.kind === "worksheet" ? item.worksheet : undefined;
    const sessionId = facts?.prep?.session_id;
    if (facts && sessionId !== undefined && prepIds.has(sessionId)) {
      const label = worksheetKindLabel(facts.output);
      const kinds = made.get(sessionId) ?? [];
      if (!kinds.includes(label)) kinds.push(label);
      made.set(sessionId, kinds);
      continue;
    }
    kept.push(item);
  }
  return { items: kept, made };
}

/** The line under a 備課 result that holds worksheets: 「做好的：學習單、閱讀理解題」. null when none. */
export function prepSubtitle(kinds: string[] | undefined): string | null {
  if (!kinds || kinds.length === 0) return null;
  return `做好的：${kinds.join("、")}`;
}
