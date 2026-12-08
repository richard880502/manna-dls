import type { CommunityCard } from "../../api/types";
import { Highlighted } from "../search/Highlighted";
import { MatchNote } from "../search/MatchNote";
import { Counts } from "./Counts";
import { Cover } from "./Cover";
import { outputLabel } from "./labels";
import { OwnerName } from "./OwnerName";

/**
 * One shared worksheet as a tile: its cover (a button that opens the preview), the title on one
 * line, the owner (as they chose to be shown) and the counts. Save and remix show over the cover
 * on hover or focus, and always on a touch screen.
 */
export function Card({
  card,
  busy,
  onOpen,
  onToggleSave,
  onRemix,
  q,
}: {
  q?: string;
  card: CommunityCard;
  busy: boolean;
  onOpen: (card: CommunityCard) => void;
  onToggleSave: (card: CommunityCard) => void;
  onRemix: (card: CommunityCard) => void;
}) {
  const kind = outputLabel(card.output);
  return (
    <li className="com-card">
      <div className="com-cover-wrap">
        <button type="button" className="com-cover-btn" aria-label={`預覽：${card.title}`} onClick={() => onOpen(card)}>
          <Cover sheet={card.cover} tint={card.id} />
        </button>
        <div className="com-hover-acts">
          {!card.is_mine && (
            <button
              type="button"
              className="secondary-button"
              aria-pressed={card.saved}
              aria-disabled={busy || undefined}
              onClick={() => {
                if (!busy) onToggleSave(card);
              }}
            >
              收藏
            </button>
          )}
          {!card.is_mine && card.allow_remix && (
            <button
              type="button"
              className="primary-button"
              aria-disabled={busy || undefined}
              onClick={() => {
                if (!busy) onRemix(card);
              }}
            >
              拿來改
            </button>
          )}
        </div>
      </div>
      <h3 className="com-title" title={card.title}>
        <Highlighted text={card.title || "未命名的學習單"} q={q} />
      </h3>
      <MatchNote match={card.match} q={q} className="clamp-2" />
      <p className="com-by">
        <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
        {kind && <span className="sr-only">，{kind}</span>}
        {card.has_note && <span className="soft-tag">有說明</span>}
      </p>
      <Counts saves={card.saves} remixes={card.remixes} stickers={card.stickers} />
    </li>
  );
}
