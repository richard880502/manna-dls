import { useId } from "react";
import type { CommunityMeta, CommunityPreview } from "../../api/types";
import { MAX_BASKET_BLOCKS, useBasket, type BasketBlock } from "./useBasket";

/**
 * 「挑大題」 in the preview's side column: the blocks the shown version prints, each with a
 * checkbox that puts it in (or takes it out of) the 組合籃. Only for a worksheet the teacher may
 * take blocks from (open to remixing, or her own).
 */
export function BlockPicker({ card, preview }: { card: CommunityMeta; preview: CommunityPreview }) {
  const ids = useId();
  const basket = useBasket();
  if ((!card.allow_remix && !card.is_mine) || preview.blocks.length === 0) return null;

  const entry = (b: CommunityPreview["blocks"][number]): BasketBlock => ({
    worksheet_id: card.id,
    block_id: b.id,
    label: b.label,
    title: b.title,
    worksheet_title: card.title,
    owner_name: card.is_mine ? `${card.owner_name}（你）` : card.owner_name,
    levels: card.levels,
  });
  const picked = preview.blocks.filter((b) => basket.has(card.id, b.id));
  const all = picked.length === preview.blocks.length;
  const full = basket.blocks.length >= MAX_BASKET_BLOCKS;
  const toggleAll = () =>
    all
      ? basket.remove(
          card.id,
          preview.blocks.map((b) => b.id),
        )
      : basket.add(preview.blocks.slice(0, Math.max(0, MAX_BASKET_BLOCKS - basket.blocks.length + picked.length)).map(entry));

  return (
    <fieldset className="com-pick" aria-describedby={`${ids}-hint`}>
      <legend>挑大題</legend>
      <label className="check-row">
        <input type="checkbox" checked={all} onChange={toggleAll} />
        全選
      </label>
      {preview.blocks.map((b) => {
        const on = basket.has(card.id, b.id);
        return (
          <label key={b.id} className="check-row">
            <input
              type="checkbox"
              checked={on}
              disabled={!on && full}
              onChange={() => (on ? basket.remove(card.id, [b.id]) : basket.add([entry(b)]))}
            />
            {b.label ? `${b.label}　` : ""}
            {b.title.trim() || "（沒有標題）"}
          </label>
        );
      })}
      <p id={`${ids}-hint`} className="field-hint">
        勾起來的大題會放進頁面下方的組合籃，可以再到別份學習單挑，最後合成一份自己的學習單（最多 {MAX_BASKET_BLOCKS} 個大題）。
      </p>
    </fieldset>
  );
}
