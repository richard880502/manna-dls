import { useEffect, useId, useRef, useState } from "react";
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
  onAsk: () => void;
  onAnswer: (text: string) => void;
  onDismiss: () => void;
}): JSX.Element {
  const { state, onAsk, onAnswer, onDismiss } = props;
  const questionId = useId();
  const answerId = `${questionId}-answer`;
  const answerRef = useRef<HTMLTextAreaElement>(null);
  const [text, setText] = useState("");
  const phase = state.phase;

  // The answer box takes focus once, when the question first opens.
  useEffect(() => {
    if (phase === "open") answerRef.current?.focus();
  }, [phase]);

  if (phase === "hint") {
    return (
      <div className="follow-up-slot">
        <div className="follow-up-hint">
          <button type="button" className="ghost-button follow-up-button" onClick={onAsk}>
            Manna 有個問題想問你
          </button>
          <button type="button" className="ghost-button follow-up-close" aria-label="不用了" onClick={onDismiss}>
            ×
          </button>
        </div>
        <ErrorText message={state.error} />
      </div>
    );
  }

  if (phase === "asking") {
    return (
      <div className="follow-up-slot">
        <p className="loading-text" role="status">
          Manna 正在想問題…
        </p>
      </div>
    );
  }

  return (
    <div className="follow-up-slot">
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
              value={text}
              aria-describedby={questionId}
              onChange={(e) => setText(e.target.value)}
            />
            <div className="button-row">
              <button
                type="button"
                className="secondary-button"
                disabled={state.busy || !text.trim()}
                onClick={() => onAnswer(text.trim())}
              >
                送出回答
              </button>
              <button type="button" className="ghost-button" onClick={onDismiss}>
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
