import { useId, useState } from "react";
import type { WsWordExtra } from "../../api/types";
import { EXTRAS, EXTRAS_ADD, EXTRAS_ADD_NOTE, EXTRAS_LABEL, onlyWordQuestions } from "../../lib/vocab";
import type { WorksheetController } from "./useWorksheet";
import { ExtraChecks } from "./WordFields";

/**
 * 加選活動 under a finished 單字學習單: the activities it does not have, to be made and put in their
 * place. One taken off the sheet is offered again; one switched off is still on it.
 */
export function AddActivities({ ws, locked }: { ws: WorksheetController; locked: boolean }) {
  const id = useId();
  const [picked, setPicked] = useState<WsWordExtra[]>([]);
  const state = ws.state;
  const steps = (state?.content.blocks ?? []).map((b) => b.word_step);
  if (!state || steps.every((s) => s === undefined)) return null;
  const onSheet = EXTRAS.map(([extra]) => extra).filter((extra) => steps.includes(extra));
  if (onSheet.length === EXTRAS.length) return null;
  // What was just added is on the sheet now, and no longer a choice.
  const chosen = picked.filter((extra) => !onSheet.includes(extra));
  return (
    <section className="ws-add-extras" aria-labelledby={id} lang="zh-Hant">
      <h2 id={id}>{EXTRAS_LABEL}</h2>
      <ExtraChecks
        value={chosen}
        onSheet={onSheet}
        unrelated={onlyWordQuestions(state.material_exam?.section)}
        disabled={locked}
        onChange={setPicked}
      />
      <button
        type="button"
        className="secondary-button small-button"
        disabled={locked || chosen.length === 0}
        onClick={() => void ws.addExtras(chosen)}
      >
        {EXTRAS_ADD}
      </button>
      <p className="quiet-note">{EXTRAS_ADD_NOTE}</p>
    </section>
  );
}
