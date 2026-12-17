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

/** 本週: the last seven days. */
const WEEK_DAYS = 7;
const SHOWN = 3;

const QUERY: Record<Mode, CommunityQuery> = {
  popular: { sort: "remixed", since_days: WEEK_DAYS, limit: SHOWN },
  newest: { sort: "newest", limit: SHOWN },
};

interface Shown {
  page: CommunityPage;
  /** True when the week had no share and the most borrowed of all time is shown instead. */
  fallback: boolean;
}

async function load(mode: Mode): Promise<Shown> {
  const page = await api.community.explore(QUERY[mode]);
  if (mode !== "popular" || page.items.length > 0) return { page, fallback: false };
  return { page: await api.community.explore({ sort: "remixed", limit: SHOWN }), fallback: true };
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
 * 「本週熱門」: the three most borrowed shares of the week, or of all time while the week has none
 * (#566), or the newest three; her own is marked.
 */
export function Trending() {
  const id = useId();
  const [mode, setMode] = useState<Mode>("popular");
  const { data, error, loading, reload } = useLoad<Shown>(() => load(mode), mode, { keepPrevious: true });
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
        <Loading label="載入中…" />
      ) : data && data.page.items.length === 0 ? (
        <p className="empty-line">還沒有分享。</p>
      ) : (
        <>
          {data?.fallback && <p className="quiet-note">這週還沒有新的分享，先看之前最受歡迎的。</p>}
          <ul className="share-list">{data?.page.items.map((card) => <Row key={card.id} card={card} />)}</ul>
        </>
      )}
    </section>
  );
}
