import type { ReactNode } from "react";

/** One tile of the home page's top strip (最近動態). */
export interface ActivityItem {
  key: string;
  /** The small picture at the left: an avatar, a sticker, a labelled square. */
  tile: ReactNode;
  /** The sentence. */
  text: ReactNode;
  /** The quiet line under it (「2 小時前」). */
  meta: string;
  /** Where it leads, if anywhere. */
  to?: string;
}

/**
 * The strip's items other than 回顧 (a colleague borrowed one of her worksheets, and the like),
 * newest first. This is where notifications (#259 PR4) put theirs; the strip collapses entirely
 * when there are none at all.
 */
export function useActivityItems(): ActivityItem[] {
  return [];
}
