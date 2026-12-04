import { useSyncExternalStore } from "react";
import { api } from "../api/client";
import type { NotificationItem, NotificationList } from "../api/types";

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

// One shared copy for the bell and the home strip, so the page asks the server once. The first
// component to use it starts the polling; when the last one goes, the copy is dropped.
let current: NotificationList | null = null;
const listeners = new Set<() => void>();
let stop: (() => void) | null = null;

function publish(next: NotificationList | null) {
  current = next;
  listeners.forEach((l) => l());
}

async function refresh() {
  try {
    publish(await api.notifications());
  } catch {
    // The next poll or focus tries again; the old list stays.
  }
}

function start() {
  void refresh();
  const timer = setInterval(() => void refresh(), NOTIFICATION_POLL_MS);
  const onFocus = () => void refresh();
  window.addEventListener("focus", onFocus);
  return () => {
    clearInterval(timer);
    window.removeEventListener("focus", onFocus);
  };
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (listeners.size === 1) stop = start();
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) {
      stop?.();
      stop = null;
      current = null;
    }
  };
}

/** Marks notifications read (all without ids): the list changes at once, then the server is told. */
async function markRead(ids?: number[]) {
  const stamp = new Date().toISOString();
  if (current) {
    const items = current.items.map((n) =>
      n.read_at === null && (!ids || ids.includes(n.id)) ? { ...n, read_at: stamp } : n,
    );
    publish({ items, unread: items.filter((n) => n.read_at === null).length });
  }
  try {
    await api.readNotifications(ids);
  } catch {
    void refresh();
  }
}

/** The teacher's notifications, reloaded on window focus and every two minutes. */
export function useNotifications() {
  const data = useSyncExternalStore(subscribe, () => current);
  return {
    items: data?.items ?? [],
    unread: data?.unread ?? 0,
    loaded: data !== null,
    reload: refresh,
    markRead,
  };
}
