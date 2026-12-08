import { useId } from "react";
import { Link } from "react-router";
import { PREP_ENTRIES, type HomeTool, type PrepEntry } from "../../lib/create";
import { HOME_Q } from "../../lib/start";

const TOOL_ENTRIES = PREP_ENTRIES.filter((e): e is PrepEntry & { tool: HomeTool } => e.tool !== null);
const REVIEW = PREP_ENTRIES.find((e) => e.tool === null);

/**
 * The options of the chat window's first question (PREP_ENTRIES, which the sidebar's 新增備課 menu
 * lists too): the three tools are buttons that choose a tool in the same window, 幫我檢核初稿 stays a
 * link to the draft-review page. The question itself is the heading of the card around them.
 */
export function PrepCards({ onChoose }: { onChoose: (tool: HomeTool) => void }) {
  const ids = useId();

  return (
    <div className="prep-cards-grid" role="group" aria-label={HOME_Q}>
      <div className="prep-cards-tools">
        {TOOL_ENTRIES.map((entry) => (
          <button
            key={entry.id}
            type="button"
            className={`prep-card is-${entry.tone}`}
            aria-labelledby={`${ids}-${entry.id}-name`}
            aria-describedby={`${ids}-${entry.id}-sub`}
            onClick={() => onChoose(entry.tool)}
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
  );
}
