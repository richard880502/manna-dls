import { isOutput, OUTPUT_LABEL } from "../../lib/bloom";
import type { CommunityShareName } from "../../api/types";

export const outputLabel = (output: string | null): string | null =>
  output !== null && isOutput(output) ? OUTPUT_LABEL[output] : null;

/** How the owner is shown to the others. */
export const SHARE_NAME_LABEL: Record<CommunityShareName, string> = { name: "公開名稱", anonymous: "匿名" };

/** What an anonymous owner is called (the server sends the same text). */
export const ANONYMOUS_NAME = "一位老師";

/**
 * What the other teachers see as the owner of one of her posts, for her own 我的分享: her 公開名稱,
 * or 「一位老師」 (匿名, or a named post while she has no 公開名稱, as the server does).
 */
export function ownNameShown(name: CommunityShareName | null, publicName: string | null | undefined): string {
  const n = publicName?.trim();
  if (name === "name" && n) return n;
  return ANONYMOUS_NAME;
}

/** The two ways of 拿來改, on a tile's menu and in the preview. */
export const REMIX_WHOLE = "整份拿來改";
export const REMIX_SOME = "只挑幾個大題";

export type CommunityTab = "explore" | "saved" | "mine";
export const COMMUNITY_TABS: ReadonlyArray<readonly [CommunityTab, string]> = [
  ["explore", "探索"],
  ["saved", "我的收藏"],
  ["mine", "我的分享"],
];
