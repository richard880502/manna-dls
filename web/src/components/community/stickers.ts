/**
 * The preset 貼紙 a teacher can give a shared worksheet (docs/COMMUNITY.md「貼紙」). Keys are the
 * API's and the database's (`0082_community_stickers.sql`, `api/src/community/stickers.rs`);
 * labels and colours live here. No free text: to change the set, change all four places.
 */
export interface StickerKind {
  key: string;
  label: string;
  /** The class that tints the round face (community.css). */
  tone: string;
}

export const STICKERS: readonly StickerKind[] = [
  { key: "perfect_for_class", label: "Perfect for my class", tone: "perfect" },
  { key: "thank_you", label: "謝謝分享", tone: "thanks" },
  { key: "students_loved_it", label: "學生很喜歡", tone: "loved" },
  { key: "so_useful", label: "好用", tone: "useful" },
  { key: "clever_idea", label: "好有創意", tone: "clever" },
];

export function stickerOf(key: string | null | undefined): StickerKind | null {
  return STICKERS.find((s) => s.key === key) ?? null;
}
