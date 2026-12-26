import { useRef, useState } from "react";
import type { WsLevel } from "../../api/types";
import { TIERED_NAME } from "../../lib/create";
import { decideSuggestions, hasSourceQuestion, waitingSuggestions } from "../../lib/worksheet";
import { InlineConfirm } from "../InlineConfirm";
import { SheetViewPicker } from "./SheetViewPicker";
import type { WorksheetController } from "./useWorksheet";

export const FIRST_NOTE = "加做基礎版和進階版；這份就是一般版，內容不會動。";
export const AGAIN_QUESTION = "重新做基礎版和進階版？一般版不會動；現在的基礎版和進階版會留在版本紀錄。";

/**
 * The row over the sheet: the version tabs (when there are several) and 「差異化學習單」, which makes
 * the 基礎版 and 進階版 from the 一般版 (#632). Making them again asks first. While 一般版 is shown,
 * a second line takes or drops all of Manna's waiting suggestions at once (#689).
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
  const row = useRef<HTMLDivElement>(null);
  const state = ws.state;
  if (!state) return null;
  const { levels, student_order } = state.content;
  const several = levels.length > 1;
  const offered = state.generated && hasSourceQuestion(state.content);
  const make = () => void ws.differentiate();
  const waiting = level === "standard" ? waitingSuggestions(state.content) : 0;
  const decideAll = (take: boolean) => {
    ws.setContent((c) => decideSuggestions(c, take));
    // The line goes with its buttons: focus stays in the row, on the version shown.
    row.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
  };

  return (
    <div className="ws-versions" ref={row}>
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
      {waiting > 0 && (
        <p className="ws-suggest ws-suggest-all">
          還有 {waiting} 個建議沒有加入。
          <button type="button" className="text-link is-plain" disabled={locked} onClick={() => decideAll(true)}>
            全部加入
          </button>
          <button type="button" className="text-link is-plain" disabled={locked} onClick={() => decideAll(false)}>
            全部不用
          </button>
        </p>
      )}
    </div>
  );
}
