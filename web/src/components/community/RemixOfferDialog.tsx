import { useRef, useState } from "react";
import { Dialog } from "../Dialog";
import { StickerRow } from "./StickerRow";
import type { RemixOffer, useCardActions } from "./useCardActions";

/**
 * After 「拿來改」 made the copy: 「送一張貼紙給作者？」, optional and easy to skip. Picking a
 * sticker sends it and opens the copy; 不用了 (or closing) just opens the copy.
 */
export function RemixOfferDialog({ actions }: { actions: ReturnType<typeof useCardActions> }) {
  const [sending, setSending] = useState(false);
  /** The offer this dialog already finished: `finishOffer` navigates, so it must run once. */
  const finished = useRef<RemixOffer | null>(null);
  const { offer } = actions;
  if (!offer) return null;
  const { card } = offer;
  const finish = () => {
    if (finished.current === offer) return;
    finished.current = offer;
    actions.finishOffer();
  };
  return (
    <Dialog
      title="已放進你的作品"
      onClose={finish}
      busy={sending}
      initialFocus="[data-offer-skip]"
    >
      <div className="com-offer">
        <p>
          〈{card.title || "未命名的學習單"}〉的副本做好了，原版已加入「我的收藏」。送一張貼紙給作者？作者只會看到貼紙的數量，不會知道是誰送的。
        </p>
        <StickerRow
          current={null}
          busy={sending}
          label="送一張貼紙給作者"
          onPick={(key) => {
            setSending(true);
            void actions.sticker(card, key).finally(() => {
              setSending(false);
              finish();
            });
          }}
          onClear={() => undefined}
        />
        <div className="button-row">
          <button
            type="button"
            className="secondary-button"
            data-offer-skip
            disabled={sending}
            onClick={finish}
          >
            不用了，去看副本
          </button>
        </div>
      </div>
    </Dialog>
  );
}
