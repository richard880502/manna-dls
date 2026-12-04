import type { ReactNode } from "react";
import { relativeTime } from "../../lib/time";
import { notificationLine, useNotifications } from "../../lib/notifications";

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

/** The most that notifications put in the strip, before 回顧. */
export const MAX_ACTIVITY_ITEMS = 2;

/** The kinds the strip shows: what colleagues did with her sheets (reminders live in the bell). */
const STRIP_KINDS = new Set(["borrowed", "sticker"]);

/**
 * The strip's items other than 回顧: a colleague borrowed one of her worksheets (or gave a sticker),
 * newest first, at most two. They come from the same copy the bell reads. The strip collapses
 * entirely when there are none at all.
 */
export function useActivityItems(): ActivityItem[] {
  const { items } = useNotifications();
  return items
    .filter((n) => STRIP_KINDS.has(n.kind))
    .slice(0, MAX_ACTIVITY_ITEMS)
    .map((n) => {
      const { text, to } = notificationLine(n);
      return {
        key: `notification-${n.id}`,
        tile: (
          <span className="activity-square" aria-hidden="true">
            {n.kind === "sticker" ? "★" : "借"}
          </span>
        ),
        text,
        meta: relativeTime(n.created_at),
        ...(to ? { to } : {}),
      };
    });
}
