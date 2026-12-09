import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";
import { api, errorMessage } from "../../api/client";
import type { ActivityPlan, PlanPartAnswer, PlanPartRef, PlanPartValue } from "../../api/types";
import { ASK_MAX_CHARS, PLAN_WORDS, planPartLabel, planPartText, withPart } from "../../lib/prep";
import { MannaWorking } from "../common";

/** Manna 的建議：`after` 一定有值，採用時直接存它。 */
type Proposal = PlanPartAnswer & { after: PlanPartValue };

/**
 * 「問 Manna」 for one plan part: ask in plain words, read the answer back here.
 * Asking saves nothing — the plan only changes through one of the ways out: 採用／改一改再存／不要
 * when Manna proposed a new value, or 知道了／再問一次 when it did not.
 */
export function PlanPartAsk({ plan, target, sessionId, turnId, onAdopt, onEditProposal, onClose }: {
  plan: ActivityPlan;
  target: PlanPartRef;
  sessionId: number;
  turnId: number;
  /** 採用: save Manna's proposal as is (the card calls savePlanPart with from_ask). */
  onAdopt: (answer: Proposal) => Promise<void>;
  /** 改一改再存: open the editor on the proposal. */
  onEditProposal: (answer: Proposal) => void;
  onClose: () => void;
}) {
  const textarea = useRef<HTMLTextAreaElement>(null);
  const answerRef = useRef<HTMLDivElement>(null);
  const [text, setText] = useState("");
  const [asking, setAsking] = useState(false);
  const [adopting, setAdopting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [answer, setAnswer] = useState<PlanPartAnswer | null>(null);

  useEffect(() => {
    // The textarea, so a keyboard teacher starts typing right away; 再問一次 brings it back.
    // The answer takes the textarea's place, so carry the focus over instead of dropping it on the page.
    if (answer) answerRef.current?.focus();
    // While asking the textarea is disabled, so it takes the focus back only once the answer is on
    // screen or the ask failed (再問一次).
    else if (!asking) textarea.current?.focus();
  }, [answer, asking]);

  async function ask(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const request = text.trim();
    if (request === "" || asking) return;
    setAsking(true);
    setError(null);
    try {
      setAnswer(await api.askPlanPart(sessionId, turnId, { ...target, request }));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setAsking(false);
    }
  }

  async function adopt(proposal: Proposal) {
    setAdopting(true);
    setError(null);
    try {
      await onAdopt(proposal);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setAdopting(false);
    }
  }

  /** 不要: the proposal is rejected and the ask box closes. */
  function decline(proposal: Proposal) {
    void api.sendDecision(proposal.interaction_id, { decision: "reject" }).catch(() => undefined);
    onClose();
  }

  const proposal: Proposal | null = answer && answer.after ? { ...answer, after: answer.after } : null;

  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Escape from any field closes the ask box; 取消 is the button way
    <form
      className="prep-plan-ask"
      aria-label={`問 Manna：${planPartLabel(plan, target)}`}
      onSubmit={(event) => void ask(event)}
      onKeyDown={(event) => {
        // Esc 在注音選字單開著時只關選字單：這時不要把打了一半的稿丟掉。正在儲存時什麼都不做。
        if (event.key !== "Escape" || event.nativeEvent.isComposing || adopting) return;
        // Esc 有建議時和 「不要」 一樣：拒絕那次互動，再關起來。
        if (proposal) decline(proposal);
        else onClose();
      }}
    >
      {answer ? (
        <div role="status" tabIndex={-1} ref={answerRef}>
          <p className="quiet-note">你問：{text.trim()}</p>
          <p className="manna-reply">{answer.reply}</p>
          {proposal ? (
            <>
              <p className="field-label">{PLAN_WORDS.proposal}</p>
              <div className="prep-plan-proposal">{planPartText(withPart(plan, target, proposal.after), target)}</div>
              <div className="prep-plan-edit-actions">
                <button type="button" className="secondary-button" disabled={adopting} onClick={() => void adopt(proposal)}>
                  {adopting ? "儲存中…" : PLAN_WORDS.adopt}
                </button>
                <button type="button" className="text-link is-plain" disabled={adopting} onClick={() => onEditProposal(proposal)}>
                  {PLAN_WORDS.adoptEdit}
                </button>
                <button type="button" className="text-link is-plain" disabled={adopting} onClick={() => decline(proposal)}>
                  {PLAN_WORDS.decline}
                </button>
              </div>
            </>
          ) : (
            <div className="prep-plan-edit-actions">
              <button type="button" className="text-link is-plain" onClick={onClose}>{PLAN_WORDS.close}</button>
              <button
                type="button"
                className="text-link is-plain"
                onClick={() => {
                  setAnswer(null);
                  setText("");
                }}
              >
                再問一次
              </button>
            </div>
          )}
        </div>
      ) : (
        <>
          <label className="field-label">
            {PLAN_WORDS.askLabel}
            <textarea
              ref={textarea}
              rows={3}
              maxLength={ASK_MAX_CHARS}
              value={text}
              disabled={asking}
              onChange={(event) => setText(event.target.value)}
            />
          </label>
          {asking ? <MannaWorking>{PLAN_WORDS.askWorking}</MannaWorking> : null}
          <div className="prep-plan-edit-actions">
            <button type="submit" className="secondary-button" disabled={asking || text.trim() === ""}>
              {PLAN_WORDS.askSend}
            </button>
            <button type="button" className="text-link is-plain" onClick={onClose}>取消</button>
          </div>
        </>
      )}
      {error ? <p className="error-text" role="alert">{error}</p> : null}
    </form>
  );
}
