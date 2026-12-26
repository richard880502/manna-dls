import { useCallback, useRef, useState } from "react";
import type { WsLevel } from "../../api/types";
import { flushSync } from "react-dom";
import { BLOCK_KIND_LABEL, moveBlock, vocabLanguage, type SheetBlock } from "../../lib/worksheet";
import { InlineConfirm } from "../InlineConfirm";
import type { SheetSelection } from "../../lib/blockRevise";
import { editorBlockText } from "../../lib/blockText";
import { flip } from "../../lib/flip";
import { prefersReducedMotion } from "../../lib/scroll";
import { MenuItem, SectionTools, menuButtonOf } from "../prep/SectionTools";
import { AddPictureDialog } from "./AddPictureDialog";
import { BlockHistoryButton } from "./BlockHistory";
import { ReviseByNotesButton, type BlockRevise } from "./BlockRevise";
import type { WorksheetController } from "./useWorksheet";
import { Icon } from "../Icon";
import type { Dispatch, RefObject, SetStateAction } from "react";
import type { BlockPatch } from "./blockPatch";
import type { BlockTarget } from "./BlockSection";

export function BlockTools({
  ws, view, level, name, locked, editorLocked, indexMoves, drag, revise, interactionId, ratingNo,
  blockTarget, targeted, reviseOpen, setReviseOpen, setDraft, patch, flash, onMoved,
}: {
  ws: WorksheetController;
  view: SheetBlock;
  /** The version shown: what 複製 copies. */
  level: WsLevel;
  name: string;
  locked: boolean;
  editorLocked: boolean;
  indexMoves: { upTo: number | null; downTo: number | null };
  drag: { setDragging: (id: string | null) => void; pointerClick: RefObject<boolean> };
  revise: BlockRevise;
  interactionId: number | null;
  ratingNo: number;
  blockTarget?: BlockTarget;
  targeted: boolean;
  reviseOpen: boolean;
  setReviseOpen: Dispatch<SetStateAction<boolean>>;
  setDraft: (selection: SheetSelection) => void;
  patch: BlockPatch["patch"];
  flash: (ids: string[]) => void;
  onMoved: () => void;
}) {
  const { block, label } = view;
  const { upTo, downTo } = indexMoves;
  const { setDragging, pointerClick } = drag;
  /** How the bottom bar names it: 「B 區」 (the exit ticket has no letter). */
  const region = label ? `${label} 區` : BLOCK_KIND_LABEL[block.kind];
  const undoable = ws.state?.undoable.includes(block.id) ?? false;
  const toggleName = block.kind === "warmup" ? "暖身" : block.kind === "exit_ticket" ? "Exit ticket" : null;
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [addingPicture, setAddingPicture] = useState(false);
  const toolsRef = useRef<HTMLDivElement>(null);
  // A block without a picture offers 加一張圖 beside its other buttons; one that has a picture keeps
  // it in 更多…, where the dialog says how many it can still take.
  const hasPicture = (block.image_slots?.length ?? 0) > 0;
  const addPictureRef = useRef<HTMLButtonElement>(null);
  // The visible button is gone once the picture is added: focus then goes to 更多….
  const addPictureReturn = useCallback(
    () => addPictureRef.current ?? toolsRef.current?.querySelector<HTMLElement>("[aria-controls]") ?? null,
    [],
  );
  const focusAfterDelete = useRef<HTMLElement | null>(null);
  // 上移／下移: the blocks that changed place slide there (pointer only; the keyboard gets the
  // result at once), and the moved block is kept in view. Reduced motion: lit for a moment instead.
  const move = (to: number) => {
    const reduced = prefersReducedMotion();
    const root = toolsRef.current?.closest(".ws-result") ?? document;
    flip({
      items: () => Array.from(root.querySelectorAll<HTMLElement>("[data-block]")),
      change: () =>
        flushSync(() => ws.setContent((c) => ({ ...c, blocks: moveBlock(c.blocks, block.id, to) }))),
      animate: pointerClick.current && !reduced,
    });
    if (reduced) onMoved();
    const el = document.getElementById(`sheet-block-${block.id}`);
    if (el && typeof el.scrollIntoView === "function") el.scrollIntoView({ block: "nearest" });
  };

  return (
    <div className="ws-tools" lang="zh-Hant" ref={toolsRef}>
      <span
        className="ws-drag"
        draggable={!locked}
        aria-hidden="true"
        title="拖曳調整順序"
        onDragStart={(e) => {
          e.dataTransfer?.setData("text/plain", block.id);
          setDragging(block.id);
        }}
        onDragEnd={() => setDragging(null)}
      >
        <Icon name="drag" className="is-glyph" />
      </span>
      <SectionTools
        name={`區塊 ${name}`}
        text={editorBlockText(view, level, ws.state ? vocabLanguage(ws.state.content, level) : "en")}
        interactionId={interactionId}
        ratingTarget={{ itemIndex: ratingNo }}
        more={
          <>
            <MenuItem disabled={locked} onClick={() => void ws.regenerate(block.id)}>
              重新產生
            </MenuItem>
            {hasPicture && (
              <MenuItem disabled={locked} onClick={() => setAddingPicture(true)}>
                加一張圖
              </MenuItem>
            )}
            {ws.state && (
              <BlockHistoryButton
                worksheetId={ws.state.id}
                blockId={block.id}
                label={`修改歷程（區塊 ${name}）`}
                className="popover-item"
                disabled={locked}
                focusAfter={menuButtonOf}
                beforeOpen={ws.flush}
                onAdopted={(done) => {
                  ws.adopt(done.worksheet);
                  flash([block.id]);
                }}
              />
            )}
            {undoable && (
              <MenuItem disabled={locked} onClick={() => void ws.undo(block.id)}>
                復原上一版
              </MenuItem>
            )}
            <MenuItem disabled={locked || upTo === null} onClick={() => upTo !== null && move(upTo)}>
              上移
            </MenuItem>
            <MenuItem disabled={locked || downTo === null} onClick={() => downTo !== null && move(downTo)}>
              下移
            </MenuItem>
            {toggleName && (
              <MenuItem disabled={locked} onClick={() => patch((b) => ({ ...b, enabled: false }), false)}>
                關掉{toggleName === "暖身" ? toggleName : ` ${toggleName}`}
              </MenuItem>
            )}
            <MenuItem disabled={locked} onClick={() => setConfirmDelete(true)}>
              刪除
            </MenuItem>
          </>
        }
      >
        <button
          type="button"
          className="decision-button"
          aria-expanded={blockTarget ? undefined : reviseOpen}
          aria-pressed={blockTarget ? targeted : undefined}
          aria-label={`改這一區（區塊 ${name}）`}
          disabled={locked || revise.running}
          onClick={() => (blockTarget ? blockTarget.onTarget(block.id, region) : setReviseOpen((o) => !o))}
        >
          改這一區
        </button>
        <button
          type="button"
          className="decision-button"
          aria-label={`加註記（區塊 ${name}）`}
          disabled={editorLocked}
          onClick={() => setDraft({ block_id: block.id, field: "block", quote: "" })}
        >
          加註記
        </button>
        <ReviseByNotesButton blockId={block.id} ctl={revise} disabled={locked} />
        {!hasPicture && (
          <button
            type="button"
            className="decision-button"
            ref={addPictureRef}
            aria-label={`加一張圖（區塊 ${name}）`}
            disabled={locked}
            onClick={() => setAddingPicture(true)}
          >
            加一張圖
          </button>
        )}
      </SectionTools>
      <InlineConfirm
        triggerLabel={null}
        className="ws-confirm"
        question="確定刪除這個區塊？"
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        disabled={locked}
        returnFocus={() => toolsRef.current?.querySelector("[aria-controls]") ?? null}
        onConfirm={(event) => {
          const heads = [...(event.currentTarget.closest("article")?.querySelectorAll<HTMLElement>(".ws-block-head") ?? [])];
          const mine = event.currentTarget.closest(".ws-block")?.querySelector<HTMLElement>(".ws-block-head");
          const at = mine ? heads.indexOf(mine) : -1;
          focusAfterDelete.current = at >= 0 ? (heads[at + 1] ?? heads[at - 1] ?? null) : null;
          ws.setContent((c) => ({ ...c, blocks: c.blocks.filter((b) => b.id !== block.id) }));
        }}
        focusAfterConfirm={() => focusAfterDelete.current ?? document.getElementById("main-content")}
      />
      {addingPicture && (
        <AddPictureDialog
          region={region}
          slotsUsed={block.image_slots?.length ?? 0}
          drawEnabled={ws.state?.images.enabled ?? false}
          onAdd={async (picture) => {
            const failed = await ws.addPicture(block.id, picture);
            if (!failed) flash([block.id]);
            return failed;
          }}
          onClose={() => setAddingPicture(false)}
          returnFocus={addPictureReturn}
        />
      )}
    </div>
  );
}
