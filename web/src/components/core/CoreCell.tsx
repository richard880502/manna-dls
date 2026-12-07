import type { FocusEvent, ReactNode } from "react";
import type { CoreQuestion } from "../../api/types";
import type { CellState } from "../../lib/core";

interface CoreCellProps {
  question: CoreQuestion;
  cellId: string;
  cell: CellState;
  isHelpActive: boolean;
  /** Emphasised first by the unit's prep route (e.g. Q1–Q3 for goal-first). */
  highlighted?: boolean;
  onAnswer: (value: string) => void;
  onToggleNoIdea: (on: boolean) => void;
  /** The whole cell (not just the textarea) gained focus from outside it. */
  onEnter?: () => void;
  /** Focus left the whole cell (not just the textarea). */
  onLeave?: () => void;
  onHelp: () => void;
  /** Rendered at the end of the fieldset, after the tools row (e.g. the follow-up prompt). */
  children?: ReactNode;
}

/** Entering and leaving mean the whole cell: focus moving between its own controls is neither. */
function fromOutside(event: FocusEvent<HTMLFieldSetElement>) {
  const next = event.relatedTarget as Node | null;
  return next === null || !event.currentTarget.contains(next);
}

export function CoreCell({
  question,
  cellId,
  cell,
  isHelpActive,
  highlighted = false,
  onAnswer,
  onToggleNoIdea,
  onEnter,
  onLeave,
  onHelp,
  children,
}: CoreCellProps) {
  const labelId = `${cellId}-label`;
  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- focus entering or leaving the cell, not a click or key handler
    <fieldset
      className={`core-cell${cell.noIdea ? " is-no-idea" : ""}${isHelpActive ? " is-help-active" : ""}${
        highlighted ? " is-route-highlight" : ""
      }`}
      aria-labelledby={labelId}
      onFocus={(event) => {
        if (fromOutside(event)) onEnter?.();
      }}
      onBlur={(event) => {
        if (fromOutside(event)) onLeave?.();
      }}
    >
      <div className="core-cell-head">
        <label id={labelId} htmlFor={`${cellId}-answer`} className="core-question">
          <span className="core-qid">{question.id}</span>
          {question.prompt}
        </label>
        {highlighted && <span className="route-highlight-tag">建議先寫</span>}
        <button
          type="button"
          className="ghost-button help-button"
          onClick={onHelp}
          aria-expanded={isHelpActive}
        >
          需要協助
        </button>
      </div>
      <textarea
        id={`${cellId}-answer`}
        rows={3}
        value={cell.answer}
        disabled={cell.noIdea}
        placeholder={cell.noIdea ? "已標記為「目前沒有想法」，取消後可繼續書寫。" : "可以留白，想到再寫。"}
        onChange={(e) => onAnswer(e.target.value)}
      />
      <div className="core-cell-tools">
        <label className="check-row no-idea-toggle">
          <input
            type="checkbox"
            checked={cell.noIdea}
            onChange={(e) => onToggleNoIdea(e.target.checked)}
          />
          目前沒有想法
        </label>
      </div>
      {children}
    </fieldset>
  );
}
