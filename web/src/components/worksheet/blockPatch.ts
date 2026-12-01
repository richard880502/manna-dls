import type { WsBlock, WsItem, WsItemTier, WsLevel, WsScaffold } from "../../api/types";
import { editedOrigin } from "../../lib/worksheet";
import type { WorksheetController } from "./useWorksheet";

export function blockPatch(ws: Pick<WorksheetController, "setContent">, blockId: string) {
  const patch = (change: (b: WsBlock) => WsBlock, touchOrigin = true) =>
    ws.setContent((c) => ({
      ...c,
      blocks: c.blocks.map((b) =>
        b.id === blockId ? { ...change(b), origin: touchOrigin ? editedOrigin(b.origin) : b.origin } : b,
      ),
    }));
  const patchItem = (id: string, change: (it: WsItem) => WsItem) =>
    patch((b) => ({
      ...b,
      items: b.items.map((it) => (it.id === id ? { ...change(it), origin: editedOrigin(it.origin) } : it)),
    }));
  const patchTier = (id: string, level: WsLevel, change: (t: WsItemTier) => WsItemTier) =>
    patchItem(id, (it) => ({
      ...it,
      tiers: (it.tiers ?? []).map((t) => (t.level === level ? change(t) : t)),
    }));
  const patchScaffold = (id: string, change: (s: WsScaffold) => WsScaffold) =>
    patch((b) => ({
      ...b,
      scaffolds: b.scaffolds.map((s) => (s.id === id ? { ...change(s), origin: editedOrigin(s.origin) } : s)),
    }));

  return { patch, patchItem, patchTier, patchScaffold };
}

export type BlockPatch = ReturnType<typeof blockPatch>;
