import { api } from "../../api/client";
import type { MyCard, MyCardInput } from "../../api/types";
import { useLoad } from "../../lib/useLoad";

/** The server's limits. Counted in Unicode characters, not UTF-16 units. */
export const INTRO_MAX = 60;
export const STAGE_MAX = 20;
export const SUBJECT_MAX = 20;

/** What 個人檔案 edits on the card; the keywords are switched in 我的關鍵字 and saved at once. */
export type CardFields = Omit<MyCardInput, "card_tags">;

export function cardFields(card: MyCard): CardFields {
  return {
    intro: card.intro,
    show_intro: card.show_intro,
    stage: card.stage,
    show_stage: card.show_stage,
    subject: card.subject,
    show_subject: card.show_subject,
    show_years: card.show_years,
  };
}

/** The keywords she put on her card. */
export function onCardTagIds(card: MyCard): number[] {
  return card.tags.filter((tag) => tag.on_card).map((tag) => tag.id);
}

/** `PUT /community/my-card` replaces the whole card: what is not being changed is sent as stored. */
export function cardInput(
  card: MyCard,
  fields: CardFields = cardFields(card),
  tags: number[] = onCardTagIds(card),
): MyCardInput {
  return { ...fields, card_tags: tags };
}

/** The server rejects over-long text; say it here first so she does not lose the form. */
export function cardFieldsError(fields: CardFields): string | null {
  // [...s] splits by code point, so an emoji counts as one character like the server does.
  if ([...fields.intro].length > INTRO_MAX) return `一句話介紹最多 ${INTRO_MAX} 個字。`;
  if ([...fields.stage].length > STAGE_MAX) return `任教學段最多 ${STAGE_MAX} 個字。`;
  if ([...fields.subject].length > SUBJECT_MAX) return `科目最多 ${SUBJECT_MAX} 個字。`;
  return null;
}

/** 「4–7 年」: the band her card shows for this many years (the server's `cards::years_label`). */
export function yearsBand(years: number): string {
  if (years <= 3) return "0–3 年";
  if (years <= 7) return "4–7 年";
  if (years <= 15) return "8–15 年";
  return "16 年以上";
}

/** Which keywords are on her card, and how to change that (for `KeywordsEditor`). */
export interface KeywordsOnCard {
  isOnCard: (id: number) => boolean;
  setOnCard: (id: number, on: boolean) => Promise<void>;
}

/**
 * Her card as stored, for 個人設定 and the welcome steps (only while the community is on). Who sees
 * a keyword saves at once through `setTagOnCard`; everything else goes through 個人檔案's 儲存.
 */
export function useMyCard(enabled: boolean) {
  // keepPrevious: a reload (after a keyword is added) must not blank the form while it runs.
  const { data, error, reload, setData } = useLoad(() => api.community.myCard(), "my-card", {
    enabled,
    keepPrevious: true,
  });
  const card = enabled ? data : null;

  async function setTagOnCard(id: number, on: boolean): Promise<void> {
    if (!card) return;
    const others = onCardTagIds(card).filter((tagId) => tagId !== id);
    // Only the keyword changes: the rest is sent as stored, never what 個人檔案 has not saved yet.
    const next = await api.community.setMyCard(cardInput(card, cardFields(card), on ? [...others, id] : others));
    setData(next);
  }

  // Only once the card is here: before that nothing says which keywords are on it.
  const keywords: KeywordsOnCard | null = card
    ? { isOnCard: (id) => card.tags.some((tag) => tag.id === id && tag.on_card), setOnCard: setTagOnCard }
    : null;

  return { card, error: enabled ? error : null, reload, setCard: setData, keywords };
}
