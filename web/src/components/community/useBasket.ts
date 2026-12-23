import { useCallback, useMemo, useSyncExternalStore } from "react";
import type { WsLevel } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { readStored, writeStored } from "../../lib/storage";

/** One picked 大題 with what the basket shows about it (the server is asked again when composing). */
export interface BasketBlock {
  worksheet_id: number;
  block_id: string;
  /** 印出的 A、B… */
  label: string;
  title: string;
  worksheet_title: string;
  owner_name: string;
  /** The card the name links to (#313); absent in a basket saved before cards, or for 「一位老師」. */
  owner_key?: string | null;
  /** The versions of its worksheet: the basket says so when they are not all the same. */
  levels: WsLevel[];
}

export const MAX_BASKET_BLOCKS = 20;

/** How much is picked, said the same by the 組合籃 bar and under the picker. */
export const basketSummary = (blocks: number, sources: number) => `已挑 ${blocks} 個大題，來自 ${sources} 份學習單`;

const keyOf = (teacherId: number | null) => `manna.community.basket:${teacherId ?? "none"}`;

/**
 * The basket lives in memory (shared by the preview and the bar) and is written through to
 * localStorage per teacher; without storage the page works the same, it just forgets on reload.
 */
const memory = new Map<string, BasketBlock[]>();
const listeners = new Set<() => void>();

function parse(raw: string | null): BasketBlock[] {
  try {
    const value: unknown = raw ? JSON.parse(raw) : [];
    if (!Array.isArray(value)) return [];
    return value.filter(
      (b): b is BasketBlock =>
        typeof b === "object" &&
        b !== null &&
        typeof (b as BasketBlock).worksheet_id === "number" &&
        typeof (b as BasketBlock).block_id === "string",
    );
  } catch {
    return [];
  }
}

function read(key: string): BasketBlock[] {
  let list = memory.get(key);
  if (!list) {
    list = parse(readStored(key));
    memory.set(key, list);
  }
  return list;
}

function write(key: string, list: BasketBlock[]) {
  memory.set(key, list);
  writeStored(key, list.length ? JSON.stringify(list) : null);
  listeners.forEach((l) => l());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** Forgets what is held in memory (tests start from the stored state). */
export function resetBasketMemory() {
  memory.clear();
}

export function useBasket() {
  const { teacher } = useApp();
  const key = keyOf(teacher?.id ?? null);
  const blocks = useSyncExternalStore(
    subscribe,
    () => read(key),
    () => read(key),
  );
  const has = useCallback(
    (worksheetId: number, blockId: string) =>
      blocks.some((b) => b.worksheet_id === worksheetId && b.block_id === blockId),
    [blocks],
  );
  const add = useCallback(
    (picked: BasketBlock[]) => {
      const current = read(key);
      const fresh = picked.filter((p) => !current.some((b) => b.worksheet_id === p.worksheet_id && b.block_id === p.block_id));
      if (fresh.length) write(key, [...current, ...fresh]);
    },
    [key],
  );
  const remove = useCallback(
    (worksheetId: number, blockIds?: string[]) =>
      write(
        key,
        read(key).filter((b) => b.worksheet_id !== worksheetId || (blockIds !== undefined && !blockIds.includes(b.block_id))),
      ),
    [key],
  );
  /** Moves the block at `index` one place up (-1) or down (+1). */
  const move = useCallback(
    (index: number, by: -1 | 1) => {
      const list = [...read(key)];
      const to = index + by;
      if (to < 0 || to >= list.length) return;
      const [moved] = list.splice(index, 1);
      if (!moved) return;
      list.splice(to, 0, moved);
      write(key, list);
    },
    [key],
  );
  const clear = useCallback(() => write(key, []), [key]);
  const worksheetIds = useMemo(() => [...new Set(blocks.map((b) => b.worksheet_id))], [blocks]);
  /** The basket's worksheets do not all have the same versions. */
  const mixedLevels = useMemo(() => {
    const signatures = new Set<string>();
    const seen = new Set<number>();
    for (const b of blocks) {
      if (seen.has(b.worksheet_id)) continue;
      seen.add(b.worksheet_id);
      signatures.add([...b.levels].sort().join(","));
    }
    return signatures.size > 1;
  }, [blocks]);
  return { blocks, has, add, remove, move, clear, worksheetIds, mixedLevels };
}
