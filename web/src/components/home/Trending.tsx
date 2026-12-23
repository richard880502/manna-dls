import { useId, useState } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import type { CommunityCard, CommunityPage, CommunityQuery } from "../../api/types";
import { useLoad } from "../../lib/useLoad";
import { BorrowCount, Thumb } from "./Thumb";
import { Loading } from "../common";

type Mode = "popular" | "newest";

const MODES: { id: Mode; label: string }[] = [
  { id: "popular", label: "最受歡迎" },
  { id: "newest", label: "最新" },
];

/** 最新 is only what was shared in these last days; 最受歡迎 has no time limit (#651). */
const NEW_DAYS = 7;
const SHOWN = 3;

const QUERY: Record<Mode, CommunityQuery> = {
  popular: { sort: "remixed", limit: SHOWN },
  newest: { sort: "newest", since_days: NEW_DAYS, limit: SHOWN },
};

const EMPTY: Record<Mode, string> = {
  popular: "還沒有分享。",
  newest: "最近 7 天沒有新的分享。",
};

interface Shown {
  /** Kept with the page: while the other mode loads, the old list stays and so must its wording. */
  mode: Mode;
  page: CommunityPage;
}

async function load(mode: Mode): Promise<Shown> {
  return { mode, page: await api.community.explore(QUERY[mode]) };
}

function Row({ card }: { card: CommunityCard }) {
  return (
    <li className={`share-row${card.is_mine ? " is-mine" : ""}`}>
      {/* Another teacher's share opens its preview on the wall, so she sees which one she chose. */}
      <Link
        className="share-link"
        to={card.is_mine ? `/worksheets/${card.id}` : "/community"}
        state={card.is_mine ? undefined : { open: card }}
      >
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

/**
 * 「社群動態」: the three most borrowed shares of all time, or the newest three of the last seven
 * days; her own is marked.
 */
export function Trending() {
  const id = useId();
  const [mode, setMode] = useState<Mode>("popular");
  const { data, error, loading, reload } = useLoad<Shown>(() => load(mode), mode, { keepPrevious: true });
  return (
    <section className="home-card trending" aria-labelledby={`${id}-title`}>
      <div className="side-card-head">
        <h2 id={`${id}-title`}>社群動態</h2>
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
        <Loading label="載入中…" />
      ) : data && data.page.items.length === 0 ? (
        <p className="empty-line">{EMPTY[data.mode]}</p>
      ) : (
        <ul className="share-list">{data?.page.items.map((card) => <Row key={card.id} card={card} />)}</ul>
      )}
    </section>
  );
}
