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

/**
 * The line under a result's title: what tells two worksheets of the same title apart (#546).
 * null when the result carries no worksheet facts.
 */
export function searchSubtitle(item: SearchItem): string | null {
  const facts = item.worksheet;
  if (!facts) return null;
  const parts: string[] = [isOutput(facts.output) ? OUTPUT_LABEL[facts.output] : "學習單"];
  if (typeof facts.version_no === "number") parts.push(`第 ${facts.version_no} 版`);
  if (facts.prep) {
    const title = facts.prep.title.trim() || "未命名的備課";
    parts.push(
      typeof facts.prep.seq === "number" ? `備課「${title}」第 ${facts.prep.seq} 則` : `備課「${title}」`,
    );
  }
  return parts.join("・");
}
