import { useCallback } from "react";
import { usePoll } from "../../lib/usePoll";
import { adminLibraryConfig } from "./prefill";

/**
 * Keep an admin list current while OCR or template extraction is running. Returns `apply`, which
 * puts what the server reported into the list rows and the upload rows.
 */
export function useListPoll<T extends { id: number }, Row extends T>(
  list: { items: Row[] | null; patch: (update: (item: Row) => Row | null) => void },
  queue: { rows: { result: T | null }[]; patchResults: (update: (result: T) => T) => void },
  load: () => Promise<{ items: T[] }>,
  isOpen: (item: T) => boolean,
  changed: (next: T, cur: T) => boolean,
) {
  const { patch } = list;
  const { patchResults } = queue;
  const apply = useCallback(
    (items: T[]) => {
      const byId = new Map(items.map((item) => [item.id, item]));
      // A row with no news stays the same object: patchResults compares identity.
      const merge = <X extends T>(cur: X): X => {
        const next = byId.get(cur.id);
        return next && changed(next, cur) ? { ...cur, ...next } : cur;
      };
      patch(merge);
      patchResults(merge);
    },
    [patch, patchResults, changed],
  );

  const open = (list.items ?? []).some(isOpen) || queue.rows.some((r) => r.result !== null && isOpen(r.result));
  usePoll(open, async (signal) => {
    const { items } = await load();
    if (!signal.aborted) apply(items);
  }, () => adminLibraryConfig.pollMs);

  return apply;
}
