// The 「已收藏」 pop-up (#646), shared like worksheetNotices.ts: the 收藏 hooks say a save went
// through, and one component shows it, whichever page or dialog the button was in.
import { useSyncExternalStore } from "react";

/** The id of the notice on screen. A new one each time, so a second save starts over. */
let current: number | null = null;
let last = 0;
const listeners = new Set<() => void>();

function publish(next: number | null) {
  current = next;
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export function useSavedNotice() {
  return useSyncExternalStore(subscribe, () => current);
}

export function announceSaved() {
  publish(++last);
}

export function dismissSaved() {
  if (current !== null) publish(null);
}
