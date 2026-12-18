import { useState } from "react";
import type { ResourceCard as Card } from "../../api/types";
import { Highlighted } from "../search/Highlighted";
import { MatchNote } from "../search/MatchNote";
import { Counts } from "./Counts";
import { LINK_KIND_LABEL, linkText, videoEmbed } from "./post";
import { PostPicture } from "./PostText";
import { OwnerName } from "./OwnerName";
import { SaveButton } from "./SaveButton";

const CHIPS_SHOWN = 3;

/**
 * Prefer the teacher's picture, then a video thumbnail, then a text cover.
 * The cover opens the detail. Links on the tile are labels only.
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
  const video = card.links.find((link) => link.kind === "video");
  const player = video && videoEmbed(video.url);
  const poster = player?.poster;
  const [failed, setFailed] = useState<string | null>(null);
  const chips = card.links.slice(0, CHIPS_SHOWN);
  const hidden = card.links.length - chips.length;
  const placeholder = video ? "影片" : card.links.length > 0 ? "連結" : "文字";
  return (
    <li className="com-card com-rcard">
      <div className="com-cover-wrap">
        <button type="button" className="com-cover-btn" aria-label={`打開：${card.title}`} onClick={() => onOpen(card)}>
          <div className={`com-cover com-tint-${card.id % 2}`}>
            {first ? (
              <PostPicture image={first} alt="" className="com-rcover-img" />
            ) : poster && failed !== poster ? (
              <img
                className="com-rcover-img"
                alt=""
                loading="lazy"
                referrerPolicy="no-referrer"
                src={poster}
                onError={() => setFailed(poster)}
              />
            ) : (
              <p className="com-cover-empty">
                <span className="com-cover-title">{card.title}</span>
                <span>{placeholder}</span>
              </p>
            )}
            {player && !first && <span className="com-play" aria-hidden="true">▶</span>}
          </div>
        </button>
        <div className="com-hover-acts">
          {!card.is_mine && (
            <SaveButton card={card} busy={busy} onToggle={() => onToggleSave(card)} />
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
              {first && link === video && player && <span className="com-play-inline" aria-hidden="true">▶</span>}
              <span className="soft-tag">{LINK_KIND_LABEL[link.kind]}</span>
              <span className="com-chip-text">
                <Highlighted text={linkText(link)} q={q} />
              </span>
            </li>
          ))}
          {hidden > 0 && <li className="com-chip">還有 {hidden} 個</li>}
        </ul>
      )}
      <div className="com-resource-meta">
        <p className="com-by">
          <OwnerName name={card.owner_name} ownerKey={card.owner_key} avatar={card.owner_avatar ?? null} mine={card.is_mine} />
        </p>
        <Counts saves={card.saves} />
      </div>
    </li>
  );
}
