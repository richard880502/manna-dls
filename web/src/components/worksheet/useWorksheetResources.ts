import { useSyncExternalStore } from "react";
import { api, errorMessage } from "../../api/client";
import type { WorksheetResourcePage } from "../../api/types";

/**
 * 搭配資源 of a worksheet, shared by the panel beside the worksheet and by the blocks that show
 * their own: one read, every place sees the same list (a plain store, as the blocks are deep in
 * another part of the page than the panel).
 */
interface Snap {
  page: WorksheetResourcePage | null;
  error: string | null;
}

const EMPTY: Snap = { page: null, error: null };
const snaps = new Map<number, Snap>();
const listeners = new Set<() => void>();

function publish(id: number, snap: Snap) {
  snaps.set(id, snap);
  listeners.forEach((l) => l());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export async function refreshResources(worksheetId: number): Promise<void> {
  try {
    publish(worksheetId, { page: await api.worksheetResources.list(worksheetId), error: null });
  } catch (err) {
    publish(worksheetId, { page: snaps.get(worksheetId)?.page ?? null, error: errorMessage(err) });
  }
}

/** Drops what is kept for a worksheet (the page is left): the next visit reads it again. */
export function forgetResources(worksheetId: number) {
  snaps.delete(worksheetId);
}

export function useWorksheetResources(worksheetId: number): Snap {
  return useSyncExternalStore(subscribe, () => snaps.get(worksheetId) ?? EMPTY);
}
