import type { WorksheetContent, WsItem, WsLevel } from "../../api/types";
import { projectSheet } from "./print";

export type HelpField = "hint" | "frame";

const SUGGESTED = { hint: "suggested_start", frame: "suggested_share" } as const;
const FIELDS: readonly HelpField[] = ["hint", "frame"];

/**
 * Manna's suggestion for a question's empty hint or frame, while it waits for the teacher (#632):
 * on 一般版 only, and not on a question whose 一般版 has the old support in its place.
 */
export function waitingSuggestion(item: WsItem, field: HelpField, level: WsLevel): string | null {
  const text = item[SUGGESTED[field]]?.trim();
  if (level !== "standard" || !text || (item[field] ?? "").trim() !== "") return null;
  return item.tiers?.some((t) => t.level === "standard") ? null : text;
}

/** 加入 (`take`) or 不用: the suggestion becomes the question's own text, or goes. */
export function decideSuggestion(item: WsItem, field: HelpField, take: boolean): WsItem {
  const text = waitingSuggestion(item, field, "standard");
  if (text === null) return item;
  const { [SUGGESTED[field]]: _gone, ...rest } = item;
  return take ? { ...rest, [field]: text } : rest;
}

/** How many suggestions wait on the 一般版 as it is shown. */
export function waitingSuggestions(content: WorksheetContent): number {
  return projectSheet(content, "standard", "student")
    .blocks.flatMap((b) => b.items)
    .reduce((n, { item }) => n + FIELDS.filter((f) => waitingSuggestion(item, f, "standard") !== null).length, 0);
}

/** 全部加入 (`take`) or 全部不用: every suggestion {@link waitingSuggestions} counts, in one change. */
export function decideSuggestions(content: WorksheetContent, take: boolean): WorksheetContent {
  const shown = new Set(projectSheet(content, "standard", "student").blocks.flatMap((b) => b.items.map(({ item }) => item)));
  return {
    ...content,
    blocks: content.blocks.map((b) => ({
      ...b,
      items: b.items.map((it) => (shown.has(it) ? FIELDS.reduce((x, f) => decideSuggestion(x, f, take), it) : it)),
    })),
  };
}
