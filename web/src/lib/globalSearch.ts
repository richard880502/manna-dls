import type { SearchKind } from "../api/types";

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
