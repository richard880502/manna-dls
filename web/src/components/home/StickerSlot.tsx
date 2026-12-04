import type { CommunityMine, CommunityMineSummary } from "../../api/types";

// Stickers (#259 PR3) in 我的分享. Nothing is shown at 0: 「收到貼紙 0 張」 reads cold.

/** 「・收到貼紙 N 張」: after 「被借用 N 次」 in the header (it brings its own 「・」). */
export function StickerTotal({ summary }: { summary: CommunityMineSummary }) {
  const n = summary.stickers ?? 0;
  if (n <= 0) return null;
  return (
    <span className="sticker-total">
      ・收到貼紙 <strong>{n}</strong> 張
    </span>
  );
}

/** 「貼紙 N」: in the quiet line under a worksheet's title. */
export function ItemSticker({ item }: { item: CommunityMine }) {
  const n = item.stickers ?? 0;
  if (n <= 0) return null;
  return <span className="share-sticker">貼紙 {n}</span>;
}
