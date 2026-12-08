import { useId } from "react";
import { PREP_ENTRIES } from "../../lib/create";
import { HOME_Q, type ChatTool } from "../../lib/start";

/**
 * The options of the chat window's first question (PREP_ENTRIES, which the sidebar's 新增備課 menu
 * lists too): every entry is a button that chooses a tool in the same window. The question itself is
 * the heading of the card around them.
 */
export function PrepCards({ onChoose }: { onChoose: (tool: ChatTool) => void }) {
  const ids = useId();

  return (
    <div className="prep-cards-grid" role="group" aria-label={HOME_Q}>
      <div className="prep-cards-tools">
        {PREP_ENTRIES.map((entry) => (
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
    </div>
  );
}
