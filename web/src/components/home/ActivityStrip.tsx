import { Link } from "react-router";
import type { Home } from "../../api/types";
import { useActivityItems, type ActivityItem } from "./useActivityItems";

/** How long ago a unit was started, in the strip's words. */
export function lookbackMeta(startedOn: string, now: Date = new Date()): string {
  const [y = 0, m = 1, d = 1] = startedOn.split("-").map(Number);
  if (m === now.getMonth() + 1 && d === now.getDate() && y < now.getFullYear()) return "那年今天";
  const months = (now.getFullYear() - y) * 12 + (now.getMonth() + 1 - m) - (now.getDate() < d ? 1 : 0);
  return months >= 1 ? `${months} 個月前` : "不久前";
}

function lookbackItem(lookback: NonNullable<Home["lookback"]>): ActivityItem {
  return {
    key: "lookback",
    tile: <span className="activity-square">回顧</span>,
    text: `你開始了〈${lookback.title}〉`,
    meta: lookbackMeta(lookback.started_on),
    to: `/units/${lookback.unit_id}`,
  };
}

/**
 * The top row: what happened lately. For now only 回顧 (a unit she started on this day in an earlier
 * year); other items come from `useActivityItems`. With nothing to show the row is not there.
 */
export function ActivityStrip({ lookback }: { lookback: Home["lookback"] }) {
  const extra = useActivityItems();
  const items = [...extra, ...(lookback ? [lookbackItem(lookback)] : [])];
  if (items.length === 0) return null;
  return (
    <section className="activity-strip" aria-label="最近動態">
      <ul>
        {items.map((item) => {
          const body = (
            <>
              <span className="activity-tile">{item.tile}</span>
              <span className="activity-body">
                <span className="activity-text">{item.text}</span>
                <span className="activity-meta">{item.meta}</span>
              </span>
            </>
          );
          return (
            <li key={item.key}>
              {item.to ? (
                <Link className="activity-item" to={item.to}>
                  {body}
                </Link>
              ) : (
                <div className="activity-item">{body}</div>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
