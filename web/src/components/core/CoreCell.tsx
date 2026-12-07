import { useEffect, useRef } from "react";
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
  // Safari (macOS and iPad) and Firefox on macOS do not focus a button or checkbox on click: the
  // pointer-down inside the cell is what tells such a blur apart from a real leave. It records the
  // element pressed, since moving the caret in the already-focused box changes no focus.
  const pointerDown = useRef<Element | null>(null);
  // Removes the one-shot focusin listener of a leave that is still waiting to be decided.
  const pendingLeave = useRef<(() => void) | null>(null);
  // The document listener must never call a stale onLeave.
  const onLeaveRef = useRef(onLeave);

  useEffect(() => {
    onLeaveRef.current = onLeave;
  }, [onLeave]);

  // A deferred leave must not outlive the cell, and must not be lost with it.
  useEffect(() => {
    return () => {
      const pending = pendingLeave.current;
      pendingLeave.current = null;
      if (pending === null) return;
      pending();
      onLeaveRef.current?.();
    };
  }, []);

  function cancelPendingLeave() {
    const pending = pendingLeave.current;
    pendingLeave.current = null;
    pending?.();
  }

  function onBlur(event: FocusEvent<HTMLFieldSetElement>) {
    const pressed = pointerDown.current;
    pointerDown.current = null;
    const next = event.relatedTarget as Node | null;
    // Focus moved between the cell's own controls: neither entering nor leaving.
    if (next !== null && event.currentTarget.contains(next)) return;
    // A blur with no relatedTarget is a click on this cell's own control only when the pointer went
    // down inside this fieldset, on an element other than the one losing focus.
    const target = event.target as Node | null;
    const clickedOwnControl =
      pressed !== null &&
      event.currentTarget.contains(pressed) &&
      (target === null || (pressed !== target && !target.contains(pressed)));
    if (next !== null || !clickedOwnControl) {
      onLeave?.();
      return;
    }
    // The click on this cell's own control blurred the box without saying where focus went: wait for
    // the next focus before deciding the cell was left.
    const fieldset = event.currentTarget;
    const onFocusIn = (focusEvent: Event) => {
      cancelPendingLeave();
      const target = focusEvent.target as Node | null;
      if (target === null || !fieldset.contains(target)) onLeaveRef.current?.();
    };
    document.addEventListener("focusin", onFocusIn);
    pendingLeave.current = () => document.removeEventListener("focusin", onFocusIn);
  }

  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- focus and pointer tracking for the cell, not a click or key handler
    <fieldset
      className={`core-cell${cell.noIdea ? " is-no-idea" : ""}${isHelpActive ? " is-help-active" : ""}${
        highlighted ? " is-route-highlight" : ""
      }`}
      aria-labelledby={labelId}
      onPointerDown={(event) => {
        pointerDown.current = event.target as Element | null;
      }}
      onFocus={(event) => {
        pointerDown.current = null;
        // A pending leave means the teacher never left: coming back is not a fresh visit.
        const resumed = pendingLeave.current !== null;
        cancelPendingLeave();
        if (!resumed && fromOutside(event)) onEnter?.();
      }}
      onBlur={onBlur}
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
