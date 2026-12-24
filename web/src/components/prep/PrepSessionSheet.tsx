import type { PrepTurn } from "../../api/types";
import { RunProgressPanel } from "../RunProgress";
import { PrepSheetPane, type SheetFlush, type SheetInfo, type SheetText } from "./PrepSheetPane";
import { WorksheetProgress } from "./WorksheetProgress";
import { SheetScaleContext, useSheetScale } from "./useSheetScale";
import { SOURCE_SHEET_LABEL, SOURCE_TURN_ID, chatResult, sheetLabel } from "../../lib/prep";
import type { CSSProperties, MutableRefObject, ReactNode } from "react";
import type { PrepTarget } from "./PrepComposer";

export function PrepSessionSheet({
  ids,
  narrow,
  tab,
  turns,
  selection: { sheetTurn, sheetTurns, setPickedTurn, targets },
  progress: { showPanel, showSteps, holdPanel, onPanelClose, onRefresh, onReady },
  editor: { editFlush, locked, flash, onLabels, proposalsKey, target, onTarget, undone, decisionSlot, onShowSheet, onDecisionSettled, draftBlock, onDraftBlockHandled },
  text,
  references,
  onInfo,
}: {
  ids: string;
  narrow: boolean;
  tab: "chat" | "sheet";
  turns: PrepTurn[];
  selection: {
    sheetTurn: PrepTurn;
    sheetTurns: PrepTurn[];
    setPickedTurn: (id: number) => void;
    targets: ReadonlyMap<number, number>;
  };
  progress: {
    showPanel: boolean;
    showSteps: boolean;
    holdPanel: boolean;
    onPanelClose: () => void;
    onRefresh: () => void;
    onReady: (turnId: number) => void;
  };
  editor: {
    editFlush: MutableRefObject<SheetFlush | null>;
    locked: boolean;
    flash: { worksheetId: number; ids: ReadonlySet<string> } | null;
    onLabels: (worksheetId: number, map: Record<string, string>) => void;
    proposalsKey: Record<number, number>;
    target: PrepTarget | null;
    onTarget: (target: PrepTarget) => void;
    undone: number;
    /** The conversation's slot for the decision card: the pane renders the card into it. */
    decisionSlot: HTMLElement | null;
    /** The card's 「我自己寫」: the page shows the worksheet (a tab of its own on a narrow screen). */
    onShowSheet: () => void;
    /** The card went away by her answer and none follows: where the focus goes. */
    onDecisionSettled: () => void;
    draftBlock?: string;
    onDraftBlockHandled: () => void;
  };
  /** 課文: the page's panel for the worksheet's own text (#345). */
  text: SheetText;
  /** 參考資料 of the paper, when the conversation that holds them is out of sight. */
  references: ReactNode;
  /** What the page shows of the worksheet on screen (its lesson, whether Manna is making it). */
  onInfo: (info: SheetInfo | null) => void;
}) {
  /**
   * The worksheet beside the conversation: Manna's progress while the turn runs, then the workspace
   * (always editable). The swap happens in one frame (`onReady`), after the worksheet has loaded.
   */
  function worksheetPane() {
    const turn = sheetTurn;
    const wsId = turn.worksheet?.id;
    if (!wsId || turn.status === "running") return <WorksheetProgress turn={turn} stepsShown={showSteps} />;
    const lastRevise = [...turns]
      .reverse()
      .find((t) => (t.kind === "revise" || t.kind === "chat") && targets.get(t.id) === wsId);
    const lastVersion = lastRevise ? (chatResult(lastRevise)?.version_no ?? "") : "";
    const versionKey = `${turn.worksheet?.version_no ?? 0}-${lastRevise?.id ?? 0}-${lastRevise?.status ?? ""}-${lastVersion}-${undone}`;
    return (
      <PrepSheetPane
        worksheetId={wsId}
        versionKey={versionKey}
        flushRef={editFlush}
        waiting={showSteps}
        onReady={() => onReady(turn.id)}
        decisionSlot={decisionSlot}
        onShowSheet={onShowSheet}
        onDecisionSettled={onDecisionSettled}
        draftBlock={draftBlock}
        onDraftBlockHandled={onDraftBlockHandled}
        text={text}
        onInfo={onInfo}
        narrow={narrow}
        chat={{
          busy: locked,
          highlight: flash && flash.worksheetId === wsId ? flash.ids : EMPTY,
          interactionId: turn.interaction_id,
          template: turn.template ?? null,
          onLabels,
          proposalsKey: proposalsKey[wsId],
          blockTarget: {
            blockId: target && target.worksheetId === wsId ? target.blockId : null,
            onTarget: (blockId, name) => {
              onTarget({ worksheetId: wsId, blockId, name });
            },
          },
        }}
      />
    );
  }

  const [scaleRef, scale] = useSheetScale(!narrow);

  return (
    <aside
      id={`${ids}-pane-sheet`}
      className="prep-split-sheet"
      ref={scaleRef}
      aria-label="目前的學習單"
      {...(narrow ? { role: "tabpanel", "aria-labelledby": `${ids}-tab-sheet` } : {})}
      hidden={narrow && tab !== "sheet"}
      style={scale > 1 ? ({ "--sheet-scale": scale } as CSSProperties) : undefined}
    >
      {sheetTurns.length > 1 && (
        <p className="prep-sheet-picker">
          <label htmlFor={`${ids}-sheet-pick`}>學習單</label>
          <select
            id={`${ids}-sheet-pick`}
            value={sheetTurn.id}
            onChange={(e) => setPickedTurn(Number(e.target.value))}
          >
            {sheetTurns.map((t) => (
              <option key={t.id} value={t.id}>
                {t.id === SOURCE_TURN_ID
                  ? `${SOURCE_SHEET_LABEL}：${t.worksheet?.title.trim() || "未命名的學習單"}`
                  : `${sheetLabel(t.seq, t.kind)}：${t.worksheet?.title.trim() || "未命名的學習單"}`}
              </option>
            ))}
          </select>
        </p>
      )}
      {references}
      {showPanel && sheetTurn.progress && (
        <RunProgressPanel
          progress={sheetTurn.progress}
          error={sheetTurn.error}
          onClose={onPanelClose}
          onCancelled={onRefresh}
          hideDone={!holdPanel}
          className="prep-turn-progress"
        />
      )}
      <SheetScaleContext.Provider value={scale}>
        <div key={sheetTurn.id}>{worksheetPane()}</div>
      </SheetScaleContext.Provider>
    </aside>
  );
}

const EMPTY: ReadonlySet<string> = new Set();
