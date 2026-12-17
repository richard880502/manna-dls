import { useId } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import { useApp } from "../../context/AppContext";
import { sessionTitle } from "../../lib/prep";
import { shortDate } from "../../lib/time";
import { useLoad } from "../../lib/useLoad";
import { Loading } from "../common";

const SHOWN = 3;

interface Row {
  key: string;
  title: string;
  href: string;
  at: string;
}

const time = (iso: string) => {
  const t = Date.parse(iso);
  return Number.isNaN(t) ? 0 : t;
};

/**
 * 「最近備課」: her three latest preps, the same items 我的備課 lists and the sidebar counts (#566):
 * prep sessions, worksheets made on their own, and stepwise lessons. The unit's five steps are on
 * the unit page.
 */
export function RecentPreps() {
  const id = useId();
  const { communityEnabled } = useApp();
  const { data, error, loading, reload } = useLoad(
    () => Promise.all([api.listPrepSessions(), api.listWorksheets(), api.listStepwiseLessons()]),
    undefined,
  );
  const rows: Row[] | null = data
    ? [
        ...data[0].sessions.map((s) => ({ key: `s${s.id}`, title: sessionTitle(s), href: `/prep/${s.id}`, at: s.updated_at })),
        // A worksheet made in a prep session is that session's row, not a row of its own.
        ...data[1]
          .filter((w) => w.prep_session_id == null)
          .map((w) => ({ key: `w${w.id}`, title: w.title || "未命名的學習單", href: `/worksheets/${w.id}`, at: w.updated_at })),
        ...data[2].map((l) => ({ key: `l${l.id}`, title: l.title, href: `/lessons/${l.id}`, at: l.updated_at })),
      ].sort((a, b) => time(b.at) - time(a.at))
    : null;
  return (
    <section className="home-card recent-preps" aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`}>
        最近備課
      </h2>
      {error ? (
        <p className="quiet-note">
          最近備課沒有讀到。
          <button type="button" className="text-link" onClick={reload}>
            再試一次
          </button>
        </p>
      ) : !rows || loading ? (
        <Loading label="載入中…" />
      ) : rows.length === 0 ? (
        <div className="empty-line">
          <p>還沒有備課。</p>
          <p className="empty-next">
            從下面的「今天想準備什麼？」開始
            {communityEnabled && <Link to="/community">看看社群分享的學習單</Link>}
          </p>
        </div>
      ) : (
        <>
          <ul className="recent-preps-list">
            {rows.slice(0, SHOWN).map((row) => (
              <li key={row.key}>
                <Link to={row.href}>{row.title}</Link>
                <span className="recent-preps-when">{shortDate(row.at)}</span>
              </li>
            ))}
          </ul>
          {rows.length > SHOWN && (
            <p className="recent-more">
              <Link className="text-link" to="/prep">
                查看全部（共 {rows.length} 份）
              </Link>
            </p>
          )}
        </>
      )}
    </section>
  );
}
