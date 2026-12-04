import type { CommunityMine, CommunityMineSummary } from "../../api/types";

// Where stickers (#259 PR3) show in 我的分享. They render nothing until then.

/** 「收到貼紙 N 張」: after 「被借用 N 次」 in the header (it brings its own 「・」). */
export function StickerTotal({ summary: _summary }: { summary: CommunityMineSummary }) {
  return null;
}

/** 「貼紙 N」: in the quiet line under a worksheet's title. */
export function ItemSticker({ item: _item }: { item: CommunityMine }) {
  return null;
}
