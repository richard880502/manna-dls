import { useId } from "react";
import { Link } from "react-router";
import type { ViewEvent } from "../../lib/recordQueue";
import { POLARITY_LABELS } from "../../lib/labels";
import { runTime } from "../../lib/runs";
import { scrollToEl } from "../../lib/scroll";
import { PolarityIcon } from "./RecordIcons";

export function RunSummary({
  events,
  startedAt,
  endedAt,
  reviewPath,
}: {
  events: readonly ViewEvent[];
  startedAt: string;
  endedAt: string;
  reviewPath?: string;
}) {
  const timelineId = useId();
  const startMs = new Date(startedAt).getTime();
  const endMs = new Date(endedAt).getTime();
  const duration = Math.max(0, endMs - startMs);

  const sorted = [...events].sort(
    (a, b) => new Date(a.device_ts).getTime() - new Date(b.device_ts).getTime()
  );

  const clamp = (ms: number) => Math.min(Math.max(ms, 0), duration);

  const markers = sorted.map((ev) => {
    const offset = clamp(new Date(ev.device_ts).getTime() - startMs);
    const pct = duration > 0 ? (offset / duration) * 100 : 0;
    return { ev, pct, offset };
  });

  function reveal(id: string) {
    const disclosure = document.getElementById(id) as HTMLDetailsElement | null;
    if (!disclosure) return;
    disclosure.open = true;
    const summary = disclosure.querySelector("summary");
    summary?.focus({ preventScroll: true });
    scrollToEl(disclosure, "nearest");
  }

  return (
    <section className="review-summary" aria-label="這節課的紀錄">
      <p className="review-totals">
        <span className="record-pill record-pill-good">
          <PolarityIcon polarity="good" size={16} />
          {POLARITY_LABELS.good} {events.filter((ev) => ev.polarity === "good").length} 次
        </span>
        <span className="record-pill record-pill-stuck">
          <PolarityIcon polarity="stuck" size={16} />
          {POLARITY_LABELS.stuck} {events.filter((ev) => ev.polarity === "stuck").length} 次
        </span>
      </p>
      <section className="run-timeline" aria-label="這節課的時間軸">
        <h2>時間軸</h2>

        <div className="run-timeline-range">
          <span>00:00</span>
          <span>{runTime(duration)}</span>
        </div>

        <div className="run-timeline-ruler" role="group" aria-label="時間軸上的書籤">
          {markers.map(({ ev, pct, offset }) => {
            const id = `${timelineId}-${ev.device_event_id}`;
            return (
              <button
                key={ev.device_event_id}
                type="button"
                className="run-timeline-marker"
                data-polarity={ev.polarity}
                style={{ left: `${pct}%` }}
                aria-label={`${runTime(offset)} ${POLARITY_LABELS[ev.polarity]}`}
                aria-controls={id}
                onClick={() => reveal(id)}
              >
                {ev.polarity === "good" ? "●" : "▲"}
              </button>
            );
          })}
        </div>

        {markers.length === 0 ? (
          <p className="field-hint">這節課沒有書籤。</p>
        ) : (
          <ol className="run-timeline-events">
            {markers.map(({ ev, offset }) => (
              <li key={ev.device_event_id}>
                <details id={`${timelineId}-${ev.device_event_id}`}>
                  <summary>
                    <span aria-hidden="true" data-polarity={ev.polarity}>
                      {ev.polarity === "good" ? "●" : "▲"}
                    </span>
                    <span className="run-timeline-offset">{runTime(offset)}</span>
                    {POLARITY_LABELS[ev.polarity]}
                  </summary>
                  {ev.note && <p className="run-timeline-note">{ev.note}</p>}
                  {reviewPath ? (
                    <Link className="text-link" to={`${reviewPath}#record-event-${ev.device_event_id}`}>
                      補寫或修改這筆
                    </Link>
                  ) : (
                    <a className="text-link" href={`#record-event-${ev.device_event_id}`}>
                      補寫或修改這筆
                    </a>
                  )}
                </details>
              </li>
            ))}
          </ol>
        )}
      </section>
    </section>
  );
}
