import { useCallback, useEffect } from "react";
import { api } from "../api/client";
import type { NotificationItem, NotificationList } from "../api/types";
import { useLoad } from "./useLoad";

/** How often the bell asks again while the page stays open. */
export const NOTIFICATION_POLL_MS = 2 * 60 * 1000;

export interface NotificationLine {
  text: string;
  /** Where the line leads; absent when the payload does not say. */
  to: string | null;
}

/** The plain Chinese line of one notification and the page it leads to. */
export function notificationLine(item: NotificationItem): NotificationLine {
  const p = item.payload;
  switch (item.kind) {
    case "borrowed":
      return { text: `有老師借用了〈${p.title ?? "你的學習單"}〉`, to: p.worksheet_id ? `/worksheets/${p.worksheet_id}` : null };
    case "sticker":
      return { text: `有老師送了貼紙給〈${p.title ?? "你的學習單"}〉`, to: p.worksheet_id ? `/worksheets/${p.worksheet_id}` : null };
    case "reflection_due":
      return {
        text: `〈${p.unit_title ?? "單元"}〉的課上完了，來補寫課後反思吧`,
        to: p.run_id ? `/runs/${p.run_id}/review` : null,
      };
    case "core_revision_due":
      return { text: `〈${p.unit_title ?? "單元"}〉教完一陣子了，來修訂單元想法吧`, to: p.unit_id ? `/units/${p.unit_id}/core` : null };
  }
}

/**
 * The teacher's notifications: loaded once, then again whenever the window regains focus and every
 * two minutes. `markRead` updates the list at once and tells the server; without ids it marks all.
 */
export function useNotifications(enabled = true) {
  const { data, reload, setData } = useLoad(() => api.notifications(), "notifications", {
    enabled,
    optional: true,
    keepPrevious: true,
  });

  useEffect(() => {
    if (!enabled) return undefined;
    const timer = setInterval(reload, NOTIFICATION_POLL_MS);
    const onFocus = () => reload();
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [enabled, reload]);

  const markRead = useCallback(
    async (ids?: number[]) => {
      const stamp = new Date().toISOString();
      const mark = (list: NotificationList): NotificationList => {
        const items = list.items.map((n) =>
          n.read_at === null && (!ids || ids.includes(n.id)) ? { ...n, read_at: stamp } : n,
        );
        return { items, unread: items.filter((n) => n.read_at === null).length };
      };
      setData((list) => (list ? mark(list) : list));
      try {
        await api.readNotifications(ids);
      } catch {
        reload();
      }
    },
    [setData, reload],
  );

  return {
    items: data?.items ?? [],
    unread: data?.unread ?? 0,
    loaded: data !== null,
    reload,
    markRead,
  };
}
