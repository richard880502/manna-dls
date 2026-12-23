// The 「學習單做好了」 notices on screen (#631), shared like the list in notifications.ts: the list
// says what is new, the notices component shows it, and the prep page can open one in place.
import { useSyncExternalStore } from "react";
import type { NotificationItem } from "../api/types";
import { NOTICE_SEEN_KEY, readStored, writeStored } from "./storage";

const MAX_NOTICES = 3;

let notices: NotificationItem[] = [];
const listeners = new Set<() => void>();
/** The newest id handled, kept here only when storage refuses it. */
let unsaved: string | null = null;
const openers = new Set<(worksheetId: number) => boolean>();

function publish(next: NotificationItem[]) {
  notices = next;
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** The notices to show, the newest first. */
export function useWorksheetNotices() {
  return useSyncExternalStore(subscribe, () => notices);
}

export function dismissNotice(id: number) {
  publish(notices.filter((n) => n.id !== id));
}

/** Drops what is on screen: the teacher has signed out. */
export function clearNotices() {
  if (notices.length > 0) publish([]);
}

/** Puts up a notice for every worksheet finished since the last list any tab looked at. */
export function announceNew(items: NotificationItem[], firstLoad: boolean) {
  // Nobody is looking: coming back reads the list again, and it is said then.
  if (document.visibilityState === "hidden") return;
  const stored = unsaved ?? readStored(NOTICE_SEEN_KEY);
  const seen = stored === null ? null : Number(stored) || 0;
  // Never lower: a newest item that disappears must not make older ones new again.
  const newest = items.reduce((max, n) => Math.max(max, n.id), seen ?? 0);
  if (newest !== seen) {
    unsaved = writeStored(NOTICE_SEEN_KEY, String(newest)) ? null : String(newest);
  }
  // The first look ever: old news stays in the bell.
  if (seen === null) return;
  // On a later list a read one still counts: the page beside the worksheet opens it by itself.
  const fresh = items.filter(
    (n) => n.kind === "worksheet_ready" && n.payload.worksheet_id && n.id > seen && (!firstLoad || n.read_at === null),
  );
  if (fresh.length > 0) publish([...fresh, ...notices].sort((a, b) => b.id - a.id).slice(0, MAX_NOTICES));
}

/** A page that already holds a worksheet shows it itself; `open` says whether it did. */
export function registerSheetOpener(open: (worksheetId: number) => boolean): () => void {
  openers.add(open);
  return () => void openers.delete(open);
}

export function openHere(worksheetId: number): boolean {
  return [...openers].some((open) => open(worksheetId));
}
