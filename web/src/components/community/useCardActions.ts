import { useCallback, useState } from "react";
import { useNavigate } from "react-router";
import { ApiError, api, errorMessage } from "../../api/client";
import type { CommunityMeta } from "../../api/types";
import { announceSaved, dismissSaved } from "../../lib/savedNotice";

/** A remix just made: the copy to open, and the card it came from (for the sticker offer). */
export interface RemixOffer {
  card: CommunityMeta;
  worksheetId: number;
}

/**
 * The 收藏 toggle of a worksheet or a resource. Optimistic, like the 有幫助／不合用 ratings: the
 * tile changes at once and goes back when the server refuses (a 404 removes it instead, as it is
 * no longer shared).
 */
export async function toggleSaved(
  card: { id: number; saved: boolean; saves: number },
  calls: { save(id: number): Promise<unknown>; unsave(id: number): Promise<unknown> },
  onChange: (id: number, change: { saved: boolean; saves: number } | null) => void,
  setBusyId: (id: number | null) => void,
  setError: (message: string | null) => void,
) {
  const saving = !card.saved;
  setBusyId(card.id);
  setError(null);
  onChange(card.id, { saved: saving, saves: saving ? card.saves + 1 : Math.max(0, card.saves - 1) });
  try {
    await (saving ? calls.save(card.id) : calls.unsave(card.id));
    if (saving) announceSaved();
    else dismissSaved();
  } catch (err) {
    if (err instanceof ApiError && err.status === 404) onChange(card.id, null);
    else onChange(card.id, { saved: card.saved, saves: card.saves });
    setError(errorMessage(err));
  } finally {
    setBusyId(null);
  }
}

/**
 * 收藏, 拿來改 and 貼紙 for a tile or the preview. `onChange` hears the new numbers (a save
 * toggled, a sticker given) or `null` when the worksheet is no longer shared (the server says
 * 404). A remix does not navigate at once: it sets `offer`, and the caller shows
 * {@link RemixOfferDialog} (a gentle, optional 送貼紙) before `finishOffer` opens the copy.
 */
export function useCardActions(onChange: (id: number, change: Partial<CommunityMeta> | null) => void) {
  const navigate = useNavigate();
  const [busyId, setBusyId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [offer, setOffer] = useState<RemixOffer | null>(null);

  const run = useCallback(
    async (card: CommunityMeta, action: () => Promise<void>) => {
      setBusyId(card.id);
      setError(null);
      try {
        await action();
      } catch (err) {
        setError(errorMessage(err));
        if (err instanceof ApiError && err.status === 404) onChange(card.id, null);
      } finally {
        setBusyId(null);
      }
    },
    [onChange],
  );

  const toggleSave = useCallback(
    (card: CommunityMeta) => toggleSaved(card, api.community, onChange, setBusyId, setError),
    [onChange],
  );

  const remix = useCallback(
    (card: CommunityMeta) =>
      run(card, async () => {
        const { worksheet_id } = await api.community.remix(card.id);
        if (!card.saved) onChange(card.id, { saved: true, saves: card.saves + 1 });
        // Already thanked: nothing to offer.
        if (card.my_sticker) void navigate(`/worksheets/${worksheet_id}`);
        else setOffer({ card, worksheetId: worksheet_id });
      }),
    [run, navigate, onChange],
  );

  /** Give, change (`sticker` set) or take back (`null`) the caller's sticker. */
  const sticker = useCallback(
    (card: CommunityMeta, sticker: string | null) =>
      run(card, async () => {
        const state = await (sticker === null
          ? api.community.takeBackSticker(card.id)
          : api.community.giveSticker(card.id, sticker));
        onChange(card.id, { my_sticker: state.my_sticker, stickers: state.stickers });
      }),
    [run, onChange],
  );

  /** The offer is over (sent, or not wanted): open the copy. */
  const finishOffer = useCallback(() => {
    if (!offer) return;
    setOffer(null);
    void navigate(`/worksheets/${offer.worksheetId}`);
  }, [offer, navigate]);

  return { busyId, error, toggleSave, remix, sticker, offer, finishOffer };
}
