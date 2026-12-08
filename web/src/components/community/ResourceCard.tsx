import type { ResourceCard as Card } from "../../api/types";
import { Highlighted } from "../search/Highlighted";
import { MatchNote } from "../search/MatchNote";
import { Counts } from "./Counts";
import { LINK_KIND_LABEL, linkText } from "./post";
import { PostPicture } from "./PostText";
import { OwnerName } from "./OwnerName";

const CHIPS_SHOWN = 3;

/**
 * One shared resource as a tile: the first picture (or a quiet block saying what it is), the title
 * on one line, the first words of the text, the links as small chips (not clickable here: the
 * whole tile opens the detail), the owner and the save count.
 */
export function ResourceTile({
  card,
  q,
  busy,
  onOpen,
  onToggleSave,
}: {
  card: Card;
  q?: string;
  busy: boolean;
  onOpen: (card: Card) => void;
  onToggleSave: (card: Card) => void;
}) {
  const first = card.images[0];
  const chips = card.links.slice(0, CHIPS_SHOWN);
  const hidden = card.links.length - chips.length;
  const placeholder = card.links.some((l) => l.kind === "video") ? "影片" : card.links.length > 0 ? "連結" : "文字";
  return (
    <li className="com-card com-rcard">
      <div className="com-cover-wrap">
        <button type="button" className="com-cover-btn" aria-label={`打開：${card.title}`} onClick={() => onOpen(card)}>
          <div className={`com-cover com-tint-${card.id % 2}`}>
            {first ? <PostPicture image={first} alt="" className="com-rcover-img" /> : <p className="com-cover-empty">{placeholder}</p>}
          </div>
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
        </div>
      </div>
      <h3 className="com-title" title={card.title}>
        <Highlighted text={card.title} q={q} />
      </h3>
      {card.match?.snippet ? (
        <MatchNote match={card.match} q={q} className="clamp-2" />
      ) : (
        card.excerpt !== "" && <p className="com-excerpt clamp-2">{card.excerpt}</p>
      )}
      {chips.length > 0 && (
        <ul className="com-chips" aria-label="連結">
          {chips.map((link, i) => (
            <li key={`${i}-${link.url}`} className="com-chip">
              <span className="soft-tag">{LINK_KIND_LABEL[link.kind]}</span>
              <span className="com-chip-text">
                <Highlighted text={linkText(link)} q={q} />
              </span>
            </li>
          ))}
          {hidden > 0 && <li className="com-chip">還有 {hidden} 個</li>}
        </ul>
      )}
      <p className="com-by">
        <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
      </p>
      <Counts saves={card.saves} />
    </li>
  );
}
