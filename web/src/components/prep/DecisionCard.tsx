import { useCallback, useId, useRef, useState } from "react";
import type { SuppliedMaterialBody } from "../../api/types";
import {
  DECISION_AGAIN,
  DECISION_AGAIN_HINT,
  DECISION_BACK,
  DECISION_GIVE,
  DECISION_GIVE_HINT,
  DECISION_LATER,
  DECISION_LATER_HINT,
  DECISION_NOT_SENT,
  DECISION_Q,
  DECISION_SELF,
  DECISION_SELF_HINT,
  DECISION_STEP,
  DECISION_WAY_HINT,
  DECISION_WHERE_Q,
  loadDismissed,
  prepDecisions,
  saveDismissed,
  type PrepDecision,
} from "../../lib/prepDecisions";
import { LibraryPicker, pickedOf } from "../library/LibraryPicker";
import { ARTICLE_WAYS, AttachDialog, PrivacyReminder, type AttachWay } from "../material/AttachDialog";
import { StartOption, StartOptions } from "../start/StartCard";
import type { WorksheetController } from "../worksheet/useWorksheet";

/**
 * One decision's body. It is keyed by the decision, so the next one starts with its own step,
 * dialog and error instead of the last one's.
 */
function DecisionBody({
  ws,
  decision,
  left,
  onDismiss,
  onShowBlock,
}: {
  ws: WorksheetController;
  decision: PrepDecision;
  left: number;
  onDismiss: (key: string) => void;
  onShowBlock: (blockId: string) => void;
}) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [step, setStep] = useState<"ask" | "where">("ask");
  const [dialog, setDialog] = useState<AttachWay | null>(null);
  const [notSent, setNotSent] = useState(false);
  const question = step === "ask" ? DECISION_Q[decision.kind](decision.name) : DECISION_WHERE_Q;
  const returnFocus = useCallback(() => headingRef.current, []);

  /** The dialog is closed first: whatever the answer, the card is what is left on the screen. */
  async function send(body: SuppliedMaterialBody) {
    setDialog(null);
    const ok = await ws.supplyMaterial(decision.blockId, body);
    if (!ok) setNotSent(true);
  }

  const selfOption = (
    <StartOption
      title={DECISION_SELF}
      hint={DECISION_SELF_HINT}
      disabled={ws.busy}
      onClick={() => {
        onDismiss(decision.key);
        onShowBlock(decision.blockId);
      }}
    />
  );
  const laterOption = (
    <StartOption title={DECISION_LATER} hint={DECISION_LATER_HINT} disabled={ws.busy} onClick={() => onDismiss(decision.key)} />
  );

  return (
    <>
      <section className="start-card prep-decision" aria-labelledby={`${id}-q`}>
        <p className="start-step">{DECISION_STEP(left)}</p>
        <h3 id={`${id}-q`} ref={headingRef} tabIndex={-1} className="prep-decision-q">
          {question}
        </h3>
        {step === "ask" && <p className="quiet-note">{decision.message}</p>}
        {step === "where" && notSent && (
          <p className="error-text" role="alert">
            {DECISION_NOT_SENT(ws.actionError)}
          </p>
        )}
        <StartOptions label={question}>
          {step === "ask" ? (
            decision.kind === "material" ? (
              <>
                <StartOption
                  title={DECISION_GIVE}
                  hint={DECISION_GIVE_HINT}
                  disabled={ws.busy}
                  onClick={() => setStep("where")}
                />
                {selfOption}
                {laterOption}
              </>
            ) : (
              <>
                <StartOption
                  title={DECISION_AGAIN}
                  hint={DECISION_AGAIN_HINT}
                  disabled={ws.busy}
                  onClick={() => void ws.regenerate(decision.blockId)}
                />
                {selfOption}
                {laterOption}
              </>
            )
          ) : (
            ARTICLE_WAYS.map(([way, label]) => (
              <StartOption
                key={way}
                title={label}
                hint={DECISION_WAY_HINT[way]}
                disabled={ws.busy}
                onClick={() => setDialog(way)}
              />
            ))
          )}
        </StartOptions>
        {step === "where" && (
          <>
            <div className="start-quiet">
              <button type="button" className="text-link is-plain" onClick={() => setStep("ask")}>
                {DECISION_BACK}
              </button>
            </div>
            {dialog === null && <PrivacyReminder />}
          </>
        )}
      </section>

      {dialog === "library" && (
        <LibraryPicker
          kind="material"
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onPickMaterial={(card) => void send({ material_id: pickedOf(card).id })}
        />
      )}
      {dialog !== null && dialog !== "library" && (
        <AttachDialog
          way={dialog}
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            if (next.way === "paste") void send({ material: { title: next.title, text: next.text } });
            else if (next.picked) void send({ material_id: next.picked.id });
          }}
        />
      )}
    </>
  );
}

/**
 * The one thing the worksheet still waits for the teacher on, asked in the conversation after it was
 * generated: a block that needs her material, or a block whose step failed. One at a time, in the
 * worksheet's order; 「我自己寫」 and 「先不處理」 are kept for this worksheet, so they are not asked again.
 */
export function DecisionCard({
  ws,
  worksheetId,
  busy,
  onShowBlock,
}: {
  ws: WorksheetController;
  worksheetId: number;
  /** A chat turn is running: nothing is asked meanwhile. */
  busy: boolean;
  /** 「我自己寫」: show that block on the worksheet. */
  onShowBlock: (blockId: string) => void;
}) {
  const [dismissed, setDismissed] = useState(() => loadDismissed(worksheetId));
  const state = ws.state;
  if (!state || state.running || busy) return null;
  const pending = prepDecisions(state.content).filter((entry) => !dismissed.includes(entry.key));
  const decision = pending[0];
  if (!decision) return null;

  function dismiss(key: string) {
    const next = [...dismissed, key];
    setDismissed(next);
    saveDismissed(worksheetId, next);
  }

  return (
    <DecisionBody
      key={decision.key}
      ws={ws}
      decision={decision}
      left={pending.length}
      onDismiss={dismiss}
      onShowBlock={onShowBlock}
    />
  );
}
