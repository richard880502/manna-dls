import { useId, useState } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import type { CommunityCard, CommunityQuery } from "../../api/types";
import { useLoad } from "../../lib/useLoad";
import { BorrowCount, Thumb } from "./Thumb";

type Mode = "popular" | "newest";

const MODES: { id: Mode; label: string }[] = [
  { id: "popular", label: "最受歡迎" },
  { id: "newest", label: "最新" },
];

/** 本週: the last seven days. */
const WEEK_DAYS = 7;
const SHOWN = 3;

const QUERY: Record<Mode, CommunityQuery> = {
  popular: { sort: "remixed", since_days: WEEK_DAYS, limit: SHOWN },
  newest: { sort: "newest", limit: SHOWN },
};

function Row({ card }: { card: CommunityCard }) {
  return (
    <li className={`share-row${card.is_mine ? " is-mine" : ""}`}>
      <Link className="share-link" to={card.is_mine ? `/worksheets/${card.id}` : "/community"}>
        <Thumb sheet={card.cover} id={card.id} />
        <span className="share-text">
          <span className="share-title">{card.title}</span>
          <span className="share-owner">{card.is_mine ? <span className="share-you">你</span> : card.owner_name}</span>
        </span>
        <BorrowCount count={card.remixes} />
      </Link>
    </li>
  );
}

/** 「本週熱門」: the three most borrowed shares of the week (or the newest three); her own is marked. */
export function Trending() {
  const id = useId();
  const [mode, setMode] = useState<Mode>("popular");
  const { data, error, loading, reload } = useLoad(() => api.community.explore(QUERY[mode]), mode, { keepPrevious: true });
  return (
    <section className="home-card trending" aria-labelledby={`${id}-title`}>
      <div className="side-card-head">
        <h2 id={`${id}-title`}>本週熱門</h2>
        <div className="pill-toggle" role="group" aria-label="排序">
          {MODES.map((m) => (
            <button key={m.id} type="button" aria-pressed={mode === m.id} onClick={() => setMode(m.id)}>
              {m.label}
            </button>
          ))}
        </div>
      </div>
      {error ? (
        <p className="quiet-note">
          沒有讀到。
          <button type="button" className="text-link" onClick={reload}>
            再試一次
          </button>
        </p>
      ) : !data && loading ? (
        <p className="quiet-note">讀取中…</p>
      ) : data && data.items.length === 0 ? (
        <p className="empty-line">{mode === "popular" ? "這週還沒有新的分享。" : "還沒有分享。"}</p>
      ) : (
        <ul className="share-list">{data?.items.map((card) => <Row key={card.id} card={card} />)}</ul>
      )}
    </section>
  );
}
