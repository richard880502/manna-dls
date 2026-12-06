import { isOutput, OUTPUT_LABEL } from "../../lib/bloom";
import type { CommunityShareName } from "../../api/types";

export const outputLabel = (output: string | null): string | null =>
  output !== null && isOutput(output) ? OUTPUT_LABEL[output] : null;

/** How the owner is shown to the others. */
export const SHARE_NAME_LABEL: Record<CommunityShareName, string> = { code: "代號", anonymous: "匿名", surname: "姓氏" };

/** What an anonymous owner is called (the server sends the same text). */
export const ANONYMOUS_NAME = "一位老師";

/**
 * What the other teachers see as the owner of one of her posts, for her own 我的分享: 「代號」,
 * 「王老師」 (issue #281), or 「一位老師」 (匿名, or 姓氏 while she has none, as the server does).
 */
export function ownNameShown(name: CommunityShareName | null, surname: string | null | undefined): string {
  if (name === "code") return SHARE_NAME_LABEL.code;
  const s = surname?.trim();
  if (name === "surname" && s) return `${s}老師`;
  return ANONYMOUS_NAME;
}

export type CommunityTab = "explore" | "saved" | "mine";
export const COMMUNITY_TABS: ReadonlyArray<readonly [CommunityTab, string]> = [
  ["explore", "探索"],
  ["saved", "我的收藏"],
  ["mine", "我的分享"],
];
