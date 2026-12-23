import { useEffect, useRef, useSyncExternalStore } from "react";
import { api } from "../api/client";
import type { NotificationItem, NotificationList } from "../api/types";
import { stickerOf } from "./stickers";
import { announceNew, clearNotices } from "./worksheetNotices";

/** How often the bell asks again while the page stays open. */
export const NOTIFICATION_POLL_MS = 2 * 60 * 1000;
/** How often it asks while a worksheet is being made, and for how long at most. */
export const WAITING_POLL_MS = 10 * 1000;
const WAITING_MAX_MS = 10 * 60 * 1000;
/** A window focus closer than this to the last refresh does not ask again. */
const FOCUS_REFRESH_MIN_MS = 15 * 1000;

export interface NotificationLine {
  text: string;
  /** Where the line leads; absent when the payload does not say. */
  to: string | null;
}

/** The parts of a sticker line when the sticker is one this client knows: 「有老師送了」 [face] 「貼紙給〈title〉」. */
export function stickerLineParts(item: NotificationItem): { before: string; sticker: string; label: string; after: string } | null {
  if (item.kind !== "sticker") return null;
  const kind = stickerOf(item.payload.sticker);
  if (!kind) return null;
  return {
    before: "有老師送了",
    sticker: kind.key,
    label: kind.label,
    after: `貼紙給〈${item.payload.title ?? "你的學習單"}〉`,
  };
}

/** The plain Chinese line of one notification and the page it leads to. */
export function notificationLine(item: NotificationItem): NotificationLine {
  const p = item.payload;
  switch (item.kind) {
    case "borrowed":
      return { text: `有老師借用了〈${p.title ?? "你的學習單"}〉`, to: p.worksheet_id ? `/worksheets/${p.worksheet_id}` : null };
    case "sticker": {
      // The stickers of a worksheet are shown in 我的分享, so the line leads there.
      const parts = stickerLineParts(item);
      return {
        text: parts ? `${parts.before}「${parts.label}」${parts.after}` : `有老師送了貼紙給〈${p.title ?? "你的學習單"}〉`,
        to: p.worksheet_id ? `/community?tab=mine&worksheet=${p.worksheet_id}` : null,
      };
    }
    case "reflection_due":
      return {
        text: p.lesson_title
          ? `〈${p.unit_title ?? "單元"}・${p.lesson_title}〉的課上完了，來補寫課後反思吧`
          : `〈${p.unit_title ?? "單元"}〉的課上完了，來補寫課後反思吧`,
        to: p.run_id ? `/runs/${p.run_id}/review` : null,
      };
    case "share_names_changed":
      return {
        text: p.public_name
          ? `分享的名字改成只有公開名稱和匿名兩種：你用代號或姓氏分享的作品，現在顯示「${p.public_name}」。可以在「我的分享」改成匿名，或在「個人設定」改名字。`
          : "分享的名字改成只有公開名稱和匿名兩種：你用代號或姓氏分享的作品，現在顯示「一位老師」。在「個人設定」填公開名稱後，可以在「我的分享」改用它分享。",
        to: "/community?tab=mine",
      };
    case "cards_launched":
      return {
        text: "你用名字分享的作品，現在會出現在你的名片上，其他老師點你的名字就看得到。可以在「我的分享」改成匿名或取消分享。",
        to: "/community?tab=mine",
      };
    case "core_revision_due":
      return { text: `〈${p.unit_title ?? "單元"}〉教完一陣子了，來修訂單元想法吧`, to: p.unit_id ? `/units/${p.unit_id}/core?revise=1` : null };
    case "worksheet_ready":
      return {
        text: `〈${p.title || "你的學習單"}〉做好了`,
        // The worksheet's address opens its conversation with this worksheet shown.
        to: p.worksheet_id ? `/worksheets/${p.worksheet_id}` : p.prep_session_id ? `/prep/${p.prep_session_id}` : null,
      };
    case "announcement":
      return { text: `更新公告：${p.title ?? ""}`, to: p.announcement_id ? `/?announcement=${p.announcement_id}` : null };
    default:
      // A newer server may send a kind this client does not know yet.
      return { text: "有一則新通知", to: null };
  }
}

// One shared copy for the bell and the home strip, so the page asks the server once. The first
// component to use it starts the polling; when the last one goes, the copy is dropped.
let current: NotificationList | null = null;
const listeners = new Set<() => void>();
let stop: (() => void) | null = null;
/** Bumped whenever the copy may be stale, so a late answer is dropped instead of published. */
let generation = 0;
let timer: ReturnType<typeof setTimeout> | null = null;
let waitingUntil = 0;
/** Whether a list has been looked at for pop-ups; one that came while the tab was hidden has not. */
let announced = false;
let lastRefreshAt = 0;

function publish(next: NotificationList | null) {
  current = next;
  listeners.forEach((l) => l());
}

async function refresh() {
  const gen = generation;
  lastRefreshAt = Date.now();
  try {
    const next = await api.notifications();
    // A mark-read (or the last listener leaving) happened while the request was out.
    if (gen !== generation || listeners.size === 0) return;
    publish(next);
    announceNew(next.items, !announced);
    if (document.visibilityState !== "hidden") announced = true;
  } catch {
    // The next poll or focus tries again; the old list stays.
  }
}

// A chain of timeouts: how long to wait is decided each time.
function startPolling() {
  if (timer !== null) return;
  const delay = Date.now() < waitingUntil ? WAITING_POLL_MS : NOTIFICATION_POLL_MS;
  timer = setTimeout(() => {
    timer = null;
    void refresh();
    startPolling();
  }, delay);
}

function stopPolling() {
  if (timer === null) return;
  clearTimeout(timer);
  timer = null;
}

/** Starts the wait again with the delay that holds now; a hidden tab has no timer to restart. */
function restartPolling() {
  if (timer === null) return;
  stopPolling();
  startPolling();
}

/** A worksheet is being made: ask often, so the notice is not two minutes late. */
export function expectWorksheet() {
  waitingUntil = Date.now() + WAITING_MAX_MS;
  restartPolling();
}

/** It is done: ask now, then as seldom as before. */
export function worksheetDone() {
  waitingUntil = 0;
  if (listeners.size === 0 || document.visibilityState === "hidden") return;
  // An answer still on its way may be from before it was done.
  generation += 1;
  void refresh();
  restartPolling();
}

/**
 * Tells the bell while this page waits for a worksheet. A page left meanwhile says nothing more,
 * so the quick asking goes on for the pages after it.
 */
export function useWorksheetWait(running: boolean) {
  const was = useRef(false);
  useEffect(() => {
    if (running) expectWorksheet();
    else if (was.current) worksheetDone();
    was.current = running;
  }, [running]);
}

function start() {
  void refresh();
  // A hidden tab is not asked; coming back refreshes at once and starts polling again.
  if (document.visibilityState !== "hidden") startPolling();
  const onFocus = () => {
    // Coming back to the window right after a refresh would only ask twice.
    if (Date.now() - lastRefreshAt < FOCUS_REFRESH_MIN_MS) return;
    void refresh();
  };
  const onVisibility = () => {
    if (document.visibilityState === "hidden") {
      stopPolling();
    } else {
      void refresh();
      startPolling();
    }
  };
  document.addEventListener("visibilitychange", onVisibility);
  window.addEventListener("focus", onFocus);
  return () => {
    stopPolling();
    document.removeEventListener("visibilitychange", onVisibility);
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
      // Whatever is still in flight belongs to a teacher who is no longer listening.
      generation += 1;
      current = null;
      announced = false;
      clearNotices();
    }
  };
}

/** Whether this item is one the mark-read covers. */
function covered(n: NotificationItem, opts?: { ids?: number[]; upToId?: number }) {
  if (n.read_at !== null) return false;
  if (opts?.ids) return opts.ids.includes(n.id);
  if (opts?.upToId !== undefined) return n.id <= opts.upToId;
  return true;
}

/** Marks notifications read: the list changes at once, then the server is told. */
async function markRead(opts?: { ids?: number[]; upToId?: number }) {
  const stamp = new Date().toISOString();
  // Whatever was in flight is stale from now on.
  generation += 1;
  if (current) {
    const before = current.items;
    const marked = before.filter((n) => covered(n, opts)).length;
    const items = before.map((n) => (covered(n, opts) ? { ...n, read_at: stamp } : n));
    publish({ items, unread: Math.max(0, current.unread - marked) });
  }
  try {
    const res = await api.readNotifications(opts);
    if (current) publish({ items: current.items, unread: res.unread });
  } catch {
    // The refresh below tries again; the optimistic list stays.
  }
  void refresh();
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
