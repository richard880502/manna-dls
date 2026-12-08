import { useId } from "react";
import { Link } from "react-router";
import { PREP_ENTRIES, type HomeTool, type PrepEntry } from "../../lib/create";
import { startPath } from "../../lib/start";

const TOOL_ENTRIES = PREP_ENTRIES.filter((e): e is PrepEntry & { tool: HomeTool } => e.tool !== null);
const REVIEW = PREP_ENTRIES.find((e) => e.tool === null);

/**
 * 「今天想準備什麼？」: the four coloured cards (PREP_ENTRIES, which the sidebar's 新增備課 menu
 * lists too). Every card is a link: the three tools go to their guided start page (/start/:tool),
 * 幫我檢核初稿 to the draft-review page.
 */
export function PrepCards() {
  const ids = useId();

  return (
    <section className="prep-cards" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>今天想準備什麼？</h2>
      <div className="prep-cards-grid">
        <div className="prep-cards-tools">
          {TOOL_ENTRIES.map((entry) => (
            <Link
              key={entry.id}
              className={`prep-card is-${entry.tone}`}
              to={startPath(entry.tool)}
              aria-labelledby={`${ids}-${entry.id}-name`}
              aria-describedby={`${ids}-${entry.id}-sub`}
            >
              <span className="prep-card-title" id={`${ids}-${entry.id}-name`}>
                {entry.title}
              </span>
              <span className="prep-card-sub" id={`${ids}-${entry.id}-sub`}>
                {entry.subtitle}
              </span>
            </Link>
          ))}
        </div>
        {REVIEW && (
          <Link
            className={`prep-card is-${REVIEW.tone}`}
            to="/draft-reviews"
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
