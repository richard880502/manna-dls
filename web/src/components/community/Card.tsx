import type { CommunityCard } from "../../api/types";
import { LEVEL_LABEL } from "../../lib/worksheet/labels";
import { shortDate } from "../../lib/time";
import { Highlighted } from "../search/Highlighted";
import { MatchNote } from "../search/MatchNote";
import { Counts } from "./Counts";
import { Cover } from "./Cover";
import { outputLabel } from "./labels";
import { OwnerName } from "./OwnerName";
import { SaveButton } from "./SaveButton";

/**
 * One shared worksheet as a tile: its cover (a button that opens the preview), the title on up to
 * two lines, the meta line (kind・versions・date), the owner (as they chose to be shown) and the
 * counts. Save, remix and 挑大題 show over the cover on hover or focus, and always on a touch screen.
 */
export function Card({
  card,
  busy,
  onOpen,
  onToggleSave,
  onRemix,
  onPick,
  q,
}: {
  q?: string;
  card: CommunityCard;
  busy: boolean;
  onOpen: (card: CommunityCard) => void;
  onToggleSave: (card: CommunityCard) => void;
  onRemix: (card: CommunityCard) => void;
  /** Open the preview at its 挑大題. */
  onPick: (card: CommunityCard) => void;
}) {
  const kind = outputLabel(card.output);
  const versions = card.levels.length > 1 ? card.levels.map((l) => LEVEL_LABEL[l]).join("／") : "";
  const meta = [kind, versions, shortDate(card.shared_at)].filter(Boolean).join("・");
  return (
    <li className="com-card">
      <div className="com-cover-wrap">
        <button type="button" className="com-cover-btn" aria-label={`預覽：${card.title}`} onClick={() => onOpen(card)}>
          <Cover sheet={card.cover} tint={card.id} title={card.title} />
        </button>
        <div className="com-hover-acts">
          {!card.is_mine && (
            <SaveButton card={card} busy={busy} onToggle={() => onToggleSave(card)} />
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
          {(card.is_mine || card.allow_remix) && (
            <button type="button" className="secondary-button" aria-haspopup="dialog" onClick={() => onPick(card)}>
              挑大題
            </button>
          )}
        </div>
      </div>
      <h3 className="com-title" title={card.title}>
        <Highlighted text={card.title || "未命名的學習單"} q={q} />
      </h3>
      {meta && <p className="com-meta">{meta}</p>}
      <MatchNote match={card.match} q={q} className="clamp-2" />
      <p className="com-by">
        <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
        {card.has_note && <span className="soft-tag">有說明</span>}
      </p>
      <Counts saves={card.saves} remixes={card.remixes} stickers={card.stickers} />
    </li>
  );
}
