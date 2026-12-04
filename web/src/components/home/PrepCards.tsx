import { useId, useRef, type KeyboardEvent } from "react";
import { Link } from "react-router";
import type { DraftReviewStart } from "../../api/types";
import { PREP_ENTRIES, type HomeTool, type PrepEntry, type Tool } from "../../lib/create";

const TOOL_ENTRIES = PREP_ENTRIES.filter((e): e is PrepEntry & { tool: HomeTool } => e.tool !== null);
const REVIEW = PREP_ENTRIES.find((e) => e.tool === null);

/**
 * 「今天想準備什麼？」: the four coloured cards (PREP_ENTRIES, which the sidebar's 新增備課 menu
 * lists too). The first three choose a tool and open the composer below them (a radiogroup: the
 * arrow keys move and choose); 幫我檢核初稿 is a link to the draft-review page.
 */
export function PrepCards({
  tile,
  busy,
  onPick,
  review,
}: {
  /** The tile in force: the one clicked, or the one the typed words point to. */
  tile: Tool | HomeTool | null;
  busy: boolean;
  onPick: (tool: HomeTool, keepFocus?: boolean) => void;
  /** What the draft-review page starts with (the article attached in the composer). */
  review: DraftReviewStart;
}) {
  const ids = useId();
  const refs = useRef<Array<HTMLButtonElement | null>>([]);
  const inGroup = TOOL_ENTRIES.some((e) => e.tool === tile);

  /** Arrow keys move through the cards and choose as they go. */
  function onKeyDown(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const forward = event.key === "ArrowRight" || event.key === "ArrowDown";
    const back = event.key === "ArrowLeft" || event.key === "ArrowUp";
    if (!forward && !back) return;
    event.preventDefault();
    const next = (index + (forward ? 1 : -1) + TOOL_ENTRIES.length) % TOOL_ENTRIES.length;
    refs.current[next]?.focus();
    onPick(TOOL_ENTRIES[next]!.tool, true);
  }

  return (
    <section className="prep-cards" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>今天想準備什麼？</h2>
      <div className="prep-cards-grid">
        <div className="prep-cards-tools" role="radiogroup" aria-label="要做什麼">
          {TOOL_ENTRIES.map((entry, i) => (
            <button
              key={entry.id}
              type="button"
              role="radio"
              aria-checked={tile === entry.tool}
              aria-labelledby={`${ids}-${entry.id}-name`}
              aria-describedby={`${ids}-${entry.id}-sub`}
              tabIndex={tile === entry.tool || (i === 0 && !inGroup) ? 0 : -1}
              ref={(el) => {
                refs.current[i] = el;
              }}
              className={`prep-card is-${entry.tone}`}
              disabled={busy}
              onClick={() => onPick(entry.tool)}
              onKeyDown={(e) => onKeyDown(e, i)}
            >
              <span className="prep-card-title" id={`${ids}-${entry.id}-name`}>
                {entry.title}
              </span>
              <span className="prep-card-sub" id={`${ids}-${entry.id}-sub`}>
                {entry.subtitle}
              </span>
            </button>
          ))}
        </div>
        {REVIEW && (
          <Link
            className={`prep-card is-${REVIEW.tone}`}
            to="/draft-reviews"
            state={review}
            aria-labelledby={`${ids}-review-name`}
            aria-describedby={`${ids}-review-sub`}
          >
            <span className="prep-card-title" id={`${ids}-review-name`}>
              {REVIEW.title}
            </span>
            <span className="prep-card-sub" id={`${ids}-review-sub`}>
              {REVIEW.subtitle}
            </span>
          </Link>
        )}
      </div>
    </section>
  );
}
