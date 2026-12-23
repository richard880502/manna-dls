import { useState } from "react";
import type { WsLevel } from "../../api/types";
import { TIERED_NAME } from "../../lib/create";
import { hasSourceQuestion } from "../../lib/worksheet";
import { InlineConfirm } from "../InlineConfirm";
import { SheetViewPicker } from "./SheetViewPicker";
import type { WorksheetController } from "./useWorksheet";

export const FIRST_NOTE = "加做基礎版和進階版；這份就是一般版，內容不會動。";
export const AGAIN_QUESTION = "重新做基礎版和進階版？一般版不會動；現在的基礎版和進階版會留在版本紀錄。";

/**
 * The row over the sheet: the version tabs (when there are several) and 「差異化學習單」, which makes
 * the 基礎版 and 進階版 from the 一般版 (#632). Making them again asks first.
 */
export function VersionsRow({
  ws,
  level,
  onLevel,
  panelId,
  locked,
}: {
  ws: WorksheetController;
  level: WsLevel;
  onLevel: (level: WsLevel) => void;
  panelId: string;
  locked: boolean;
}) {
  const [asking, setAsking] = useState(false);
  const state = ws.state;
  if (!state) return null;
  const { levels, student_order } = state.content;
  const several = levels.length > 1;
  const offered = state.generated && hasSourceQuestion(state.content);
  const make = () => void ws.differentiate();

  return (
    <div className="ws-versions">
      {/* One version only: no tab that says 「一般版」 for nothing. */}
      <SheetViewPicker levels={levels} level={level} onLevel={onLevel} panelId={panelId} label="版本" studentOrder={student_order} />
      {offered &&
        (several ? (
          <InlineConfirm
            as="div"
            variant="ghost"
            triggerLabel={TIERED_NAME}
            triggerClassName="secondary-button small-button"
            triggerDisabled={locked}
            open={asking && !locked}
            onOpenChange={setAsking}
            groupLabel="重新做差異化學習單"
            question={<span>{AGAIN_QUESTION}</span>}
            confirmLabel="重新做"
            closeOnConfirm
            onConfirm={make}
          />
        ) : (
          <>
            <button type="button" className="secondary-button small-button" disabled={locked} onClick={make}>
              {TIERED_NAME}
            </button>
            <span className="quiet-note">{FIRST_NOTE}</span>
          </>
        ))}
    </div>
  );
}
