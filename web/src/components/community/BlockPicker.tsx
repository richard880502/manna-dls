import { useId, type Ref } from "react";
import type { CommunityPreviewBlock, WsLevel } from "../../api/types";
import { MAX_BASKET_BLOCKS, basketSummary, useBasket, type BasketBlock } from "./useBasket";

/** The worksheet the blocks are of, as the basket shows it. */
export interface PickSource {
  worksheetId: number;
  title: string;
  ownerName: string;
  /** The card the name links to; null for 「一位老師」. */
  ownerKey: string | null;
  levels: WsLevel[];
  blocks: CommunityPreviewBlock[];
}

/**
 * 「挑大題」: the blocks of one worksheet (the preview's shown version, or the student sheet of
 * the teacher's own), each with a checkbox that puts it in (or takes it out of) the 組合籃. The
 * caller decides whether the worksheet may be taken from at all, and gives a `ref` to move the
 * focus here (without one a click beside a checkbox must not focus the group).
 */
export function BlockPicker({
  worksheetId,
  title,
  ownerName,
  ownerKey,
  levels,
  blocks,
  ref,
  onDone,
  legend = "挑大題",
}: PickSource & {
  /** The group's heading; the preview of another's worksheet says 只挑幾個大題. */
  legend?: string;
  ref?: Ref<HTMLFieldSetElement>;
  /** Offers 完成 once something is picked; left out where the caller has its own. */
  onDone?: () => void;
}) {
  const ids = useId();
  const basket = useBasket();
  if (blocks.length === 0) return null;

  const entry = (b: CommunityPreviewBlock): BasketBlock => ({
    worksheet_id: worksheetId,
    block_id: b.id,
    label: b.label,
    title: b.title,
    worksheet_title: title,
    owner_name: ownerName,
    owner_key: ownerKey,
    levels,
  });
  const picked = blocks.filter((b) => basket.has(worksheetId, b.id));
  const all = picked.length === blocks.length;
  const full = basket.blocks.length >= MAX_BASKET_BLOCKS;
  const toggleAll = () =>
    all
      ? basket.remove(
          worksheetId,
          blocks.map((b) => b.id),
        )
      : basket.add(blocks.slice(0, Math.max(0, MAX_BASKET_BLOCKS - basket.blocks.length + picked.length)).map(entry));

  return (
    <fieldset className="com-pick" aria-describedby={`${ids}-hint`} ref={ref} tabIndex={ref ? -1 : undefined}>
      <legend>{legend}</legend>
      <label className="check-row">
        <input type="checkbox" checked={all} onChange={toggleAll} />
        全選
      </label>
      {blocks.map((b) => {
        const on = basket.has(worksheetId, b.id);
        return (
          <label key={b.id} className="check-row">
            <input
              type="checkbox"
              checked={on}
              disabled={!on && full}
              onChange={() => (on ? basket.remove(worksheetId, [b.id]) : basket.add([entry(b)]))}
            />
            {b.label ? `${b.label}　` : ""}
            {b.title.trim() || "（沒有標題）"}
          </label>
        );
      })}
      <p id={`${ids}-hint`} className="field-hint">
        勾起來的大題會放進頁面下方的組合籃，可以再到別份學習單挑，最後合成一份自己的學習單（最多 {MAX_BASKET_BLOCKS} 個大題）。
      </p>
      {/* A dialog covers the 組合籃 bar, so what was picked is said here too. */}
      <div className="com-pick-done">
        <p aria-live="polite">
          {basket.blocks.length === 0 ? "還沒有挑大題。" : basketSummary(basket.blocks.length, basket.worksheetIds.length)}
        </p>
        {onDone && basket.blocks.length > 0 && (
          <button type="button" className="secondary-button" onClick={onDone}>
            完成
          </button>
        )}
      </div>
    </fieldset>
  );
}
