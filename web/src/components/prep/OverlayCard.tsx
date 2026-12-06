import type { WsOverlaySummary } from "../../api/types";

/**
 * OverlayCard renders the summary card shown on the teacher overlay version.
 * It replaces the old workflow of comparing two PDFs page-by-page to find
 * what the more-supported version added (issue #289).
 */
export function OverlayCard({ summary }: { summary: WsOverlaySummary }) {
  return (
    <section className="ws-overlay-card" aria-label="版本摘要">
      <p className="ws-overlay-title">{summary.title}</p>
      {summary.counts.length === 0 ? (
        <p>這個版本沒有比底稿多的鷹架。</p>
      ) : (
        <ul className="ws-overlay-counts">
          {summary.counts.map((c) => (
            <li key={c.kind} className={`ws-added-${c.kind}`}>
              <span aria-hidden="true">{c.icon}</span> {c.text}
            </li>
          ))}
        </ul>
      )}
      {summary.warnings?.map((w) => (
        <p key={w} className="ws-overlay-warning" role="note">
          注意：{w}
        </p>
      ))}
    </section>
  );
}
