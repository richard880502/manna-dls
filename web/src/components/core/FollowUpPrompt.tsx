import { useEffect, useId, useRef } from "react";
import type { JSX } from "react";
import type { CoreFollowUp } from "../../api/types";
import { ErrorText } from "../common";

export type FollowUpPhase = "hint" | "asking" | "open" | "answered";

export interface FollowUpState {
  followUp: CoreFollowUp;
  /** The cell answer the follow-up was offered for; a hint for an older answer is hidden. */
  answer: string;
  phase: FollowUpPhase;
  question: string | null;
  /** What the teacher has typed so far; kept in the page state so a remount does not lose it. */
  draft: string;
  /** Set together with phase "open" right after the teacher clicked the hint: focus the box once. */
  focusOnOpen: boolean;
  error: string | null;
  busy: boolean;
}

/**
 * 「Manna 有個問題想問你」 (#286): the follow-up question sits under a CoRe cell the teacher has
 * written. Manna asks one question about that answer; the teacher may answer it or ignore it,
 * and it never blocks writing.
 */
export function FollowUpPrompt(props: {
  state: FollowUpState;
  /** The id CorePage gives the cell, so focus goes back to its answer box after a dismissal. */
  cellId: string;
  onAsk: () => void;
  onDraft: (text: string) => void;
  onAnswer: (text: string) => void;
  onDismiss: () => void;
  /** The answer box took focus: the one-shot focus request is spent. */
  onFocused: () => void;
}): JSX.Element {
  const { state, cellId, onAsk, onDraft, onAnswer, onDismiss, onFocused } = props;
  const questionId = useId();
  const answerId = `${questionId}-answer`;
  const answerRef = useRef<HTMLTextAreaElement>(null);
  const slotRef = useRef<HTMLDivElement>(null);
  const phase = state.phase;
  // CorePage passes a new inline onFocused on every render, so the focus effect reads it from here.
  const onFocusedRef = useRef(onFocused);

  useEffect(() => {
    onFocusedRef.current = onFocused;
  }, [onFocused]);

  // The answer box takes focus once, right after the teacher clicked the hint. The request is spent
  // whether or not focus moved: a question that arrives while the teacher is typing in another cell
  // must not pull focus in on a later render, and a remount (switching 重要概念 tabs) never focuses.
  useEffect(() => {
    if (!state.focusOnOpen || phase !== "open") return;
    const active = document.activeElement;
    const stillHere = active === document.body || (slotRef.current?.contains(active) ?? false);
    if (stillHere) answerRef.current?.focus();
    onFocusedRef.current();
  }, [state.focusOnOpen, phase]);

  /** The hint is gone: put the teacher back where they were writing. */
  function dismiss() {
    onDismiss();
    const textarea = document.getElementById(`${cellId}-answer`);
    if (textarea instanceof HTMLTextAreaElement && !textarea.disabled) textarea.focus();
  }

  // 「Manna 正在想問題…」 keeps the very same button on screen, so the click stays focused and a
  // failed ask leaves the teacher on it.
  if (phase === "hint" || phase === "asking") {
    const asking = phase === "asking";
    return (
      <div className="follow-up-slot" ref={slotRef}>
        <div className="follow-up-hint">
          <button
            type="button"
            className="ghost-button follow-up-button"
            aria-disabled={asking ? true : undefined}
            onClick={() => {
              if (asking) return;
              onAsk();
            }}
          >
            Manna 有個問題想問你
          </button>
          {asking ? (
            <p className="loading-text" role="status">
              Manna 正在想問題…
            </p>
          ) : null}
          <button type="button" className="ghost-button follow-up-close" aria-label="不用了" onClick={dismiss}>
            ×
          </button>
        </div>
        <ErrorText message={state.error} />
      </div>
    );
  }

  return (
    <div className="follow-up-slot" ref={slotRef}>
      <section className="follow-up" aria-label="Manna 的問題">
        <p className="follow-up-question" id={questionId}>
          {state.question}
        </p>
        {phase === "open" ? (
          <>
            <label className="field-label" htmlFor={answerId}>
              你的回答（可以不回答）
            </label>
            <textarea
              id={answerId}
              ref={answerRef}
              rows={2}
              maxLength={2000}
              value={state.draft}
              aria-describedby={questionId}
              onChange={(e) => onDraft(e.target.value)}
            />
            <div className="button-row">
              <button
                type="button"
                className="secondary-button"
                disabled={state.busy || !state.draft.trim()}
                onClick={() => onAnswer(state.draft.trim())}
              >
                送出回答
              </button>
              <button type="button" className="ghost-button" onClick={dismiss}>
                先不用
              </button>
            </div>
            <ErrorText message={state.error} />
          </>
        ) : (
          <p className="follow-up-done" role="status">
            已送出你的回答。
          </p>
        )}
      </section>
    </div>
  );
}
