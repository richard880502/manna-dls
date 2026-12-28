import { useEffect, useId, useRef, useState } from "react";
import type { WsAudience, WsBlock, WsLevel } from "../../api/types";
import {
  BLOCK_KIND_LABEL,
  INFO_FUNCTION_LABEL,
  isFromManna,
  moveBlock,
  newItem,
  itemHasAnswer,
  printedNumbers,
  renumberRefs,
  withoutOwnNumber,
  type SheetBlock,
} from "../../lib/worksheet";
import { blockBloomLine, isBloom, matchesFilter, type BloomFilter } from "../../lib/bloom";
import { holdsBlock, type SheetSelection } from "../../lib/blockRevise";
import { needsMaterial } from "../../lib/templates";
import { SUPPLIED_NOTE } from "../../lib/prepDecisions";
import { RULE_PAGE_NOTE, isDiscover } from "../../lib/pattern";
import { SheetText } from "./SheetText";
import { BlockReviseArea, ReviseForm, type BlockRevise } from "./BlockRevise";
import { GlossaryBox } from "./Glossary";
import { SlotPicture } from "./SlotPicture";
import { BlockResources } from "./ResourcesPanel";
import type { WorksheetController } from "./useWorksheet";
import { blockPatch } from "./blockPatch";
import { BlockExplanation } from "./BlockExplanation";
import { BlockSource } from "./BlockSource";
import { BlockTools } from "./BlockTools";
import { ItemEditor } from "./ItemEditor";
import { PrintedAs } from "./PrintedAs";
import { RestoreScaffolds, ScaffoldEditor } from "./ScaffoldEditor";
import type { SupportMemory } from "./TierEditor";
import { RestoreWordTable, WordTable } from "./WordTables";

/** How long a moved block stays lit when the movement itself is not played (reduced motion). */
const MOVED_MS = 1000;

interface BlockProps {
  ws: WorksheetController;
  view: SheetBlock;
  /** The version shown (a 差異化學習單 question edits this version's part). */
  level: WsLevel;
  index: number;
  /** Where 上移／下移 put the block: the place of the block shown before (after) it, so a move is
   * always visible, also while the Bloom filter hides some blocks; null at either end. */
  upTo: number | null;
  downTo: number | null;
  audience: WsAudience;
  locked: boolean;
  dragging: string | null;
  setDragging: (id: string | null) => void;
  /** Show only the items at this Bloom level (the distribution bar); null shows all. */
  filter: BloomFilter;
  /** 逐區修改與註記 */
  revise: BlockRevise;
  /** A 差異化學習單: a question added here gets its part in every version. */
  tiered: boolean;
  supportMemory: SupportMemory;
  /** The AI call that made this block, for 有幫助／不合用 (null: nothing to rate). */
  interactionOf: (block: WsBlock) => number | null;
  /** This block's 1-based place on the printed sheet: which part of a shared AI call a rating is about. */
  ratingNo: number;
  /** Manna changed this block a moment ago. */
  changed: boolean;
  /** 改這一區 asks the page's bottom bar (the prep conversation) instead of opening a form here. */
  blockTarget?: BlockTarget;
  targeted: boolean;
  flash: (ids: string[]) => void;
}

/** The prep page's bottom bar revises one block of this worksheet: 改這一區 points it at the block. */
export interface BlockTarget {
  blockId: string | null;
  onTarget: (blockId: string, region: string) => void;
}

export function BlockSection({
  ws,
  view,
  level,
  index,
  upTo,
  downTo,
  audience,
  locked: editorLocked,
  dragging,
  setDragging,
  filter,
  revise,
  tiered,
  supportMemory,
  interactionOf,
  ratingNo,
  changed,
  blockTarget,
  targeted,
  flash,
}: BlockProps) {
  const { block, label } = view;
  // While Manna revises this block, or its proposal waits for 採用／放棄, the block stays as it is.
  const held = holdsBlock(revise.proposalOf(block.id));
  const locked = editorLocked || held;
  const [reviseOpen, setReviseOpen] = useState(false);
  const [draft, setDraft] = useState<SheetSelection | null>(null);
  const numbers = new Map(view.items.map(({ item, no }) => [item.id, no]));
  const printed = printedNumbers(view.items);
  /** What prints for a text that names questions by number, when it differs from the stored text. */
  const printedAs = (text: string) => {
    const out = renumberRefs(text, printed);
    return out !== text ? out : null;
  };
  /** A question prints without a number of its own at the start (the sheet numbers it). */
  const promptPrintedAs = (text: string) => {
    const out = renumberRefs(withoutOwnNumber(text), printed);
    return out !== text ? out : null;
  };
  const shownItems = view.items.filter(({ item }) => matchesFilter(item.bloom, filter));
  const bloomLine = blockBloomLine(view.items.map(({ item }) => item));
  const levels = ws.state?.content.levels ?? [];
  const teacher = audience === "teacher";
  // 看答案: the student view can open one block's answers; they are drawn as the teacher view draws them.
  const [revealed, setRevealed] = useState(false);
  const answersId = useId();
  const hasAnswers = view.items.some(({ item }) => itemHasAnswer(item));
  const canReveal = !teacher && hasAnswers;
  const showAnswers = teacher || (revealed && hasAnswers);
  const name = label || BLOCK_KIND_LABEL[block.kind];
  const edits = blockPatch(ws, block.id);
  const { patch } = edits;
  const [over, setOver] = useState(false);
  /** Whether the last click inside this block came from a pointer (keyboard activation has detail 0). */
  const pointerClick = useRef(false);
  const [moved, setMoved] = useState(false);
  useEffect(() => {
    if (!moved) return undefined;
    const timer = setTimeout(() => setMoved(false), MOVED_MS);
    return () => clearTimeout(timer);
  }, [moved]);

  const procedural = view.scaffolds.filter((s) => s.type === "procedural");
  const supports = view.scaffolds.filter((s) => s.type !== "procedural");

  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- drop target for the drag handle; 上移／下移 are the keyboard way
    <section
      id={`sheet-block-${block.id}`}
      data-block={block.id}
      className={`ws-block${isFromManna(block.origin) ? " is-manna" : ""}${over ? " is-drop" : ""}${changed || moved ? " is-changed" : ""}${targeted ? " is-targeted" : ""}`}
      aria-label={`區塊 ${name}`}
      onClickCapture={(e) => {
        pointerClick.current = e.detail > 0;
      }}
      onDragOver={(e) => {
        if (dragging && dragging !== block.id) {
          e.preventDefault();
          setOver(true);
        }
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        if (dragging && dragging !== block.id) {
          ws.setContent((c) => ({ ...c, blocks: moveBlock(c.blocks, dragging, index) }));
        }
        setDragging(null);
      }}
    >
      <BlockTools
        ws={ws} view={view} level={level} name={name} locked={locked} editorLocked={editorLocked}
        indexMoves={{ upTo, downTo }} drag={{ setDragging, pointerClick }}
        revise={revise} interactionId={interactionOf(block)} ratingNo={ratingNo}
        blockTarget={blockTarget} targeted={targeted} reviseOpen={reviseOpen}
        setReviseOpen={setReviseOpen} setDraft={setDraft} patch={patch}
        flash={flash} onMoved={() => setMoved(true)}
      />

      {reviseOpen && !held && (
        <ReviseForm name={`區塊 ${name}`} blockId={block.id} ctl={revise} onDone={() => setReviseOpen(false)} />
      )}
      <BlockReviseArea
        blockId={block.id}
        ctl={revise}
        numberOf={(id) => numbers.get(id)}
        draft={draft}
        onDraftDone={() => setDraft(null)}
      />

      <h3 className="ws-block-head" tabIndex={-1}>
        {/* 「Part A · …」 has the letter already: printed once, as in the export. */}
        {label && !block.title.startsWith(`Part ${label} ·`) && <span className="ws-letter">{label}.</span>}
        <SheetText
          label={`區塊標題 ${name}`}
          polish={{ field: "block_title", block_id: block.id }}
          className="is-title"
          note={{ block_id: block.id, field: "title", onNote: setDraft }}
          value={block.title}
          placeholder="這一區的英文標題"
          disabled={locked}
          onChange={(title) => patch((b) => ({ ...b, title }))}
        />
        {canReveal && (
          <button
            type="button"
            className="text-link is-plain ws-reveal"
            lang="zh-Hant"
            aria-expanded={showAnswers}
            aria-controls={answersId}
            aria-label={`${showAnswers ? "收起答案" : "看答案"} ${name}`}
            onClick={() => setRevealed((r) => !r)}
          >
            {showAnswers ? "收起答案" : "看答案"}
          </button>
        )}
      </h3>
      {block.pattern_step === "rule" && ws.state && isDiscover(ws.state.content, ws.state.settings) && (
        <p className="quiet-note" lang="zh-Hant" role="note">
          {RULE_PAGE_NOTE}
        </p>
      )}
      <BlockSource ws={ws} blockId={block.id} />
      <BlockExplanation ws={ws} blockId={block.id} name={name} />
      <BlockResources worksheetId={ws.state?.id ?? 0} blockId={block.id} />
      {teacher && bloomLine && (
        <p className="ws-bloom-line" lang="zh-Hant">
          {bloomLine}
        </p>
      )}
      {isFromManna(block.origin) && (
        <p className="manna-label ws-origin" lang="zh-Hant">
          <span className="star" aria-hidden="true" />
          {block.origin === "ai" ? "Manna 產生" : "Manna 產生，你改過"}
          {block.info_function ? `，${INFO_FUNCTION_LABEL[block.info_function]}` : ""}
        </p>
      )}
      {block.message &&
        (needsMaterial(block.message) ? (
          <div className="ws-message is-needs-material" lang="zh-Hant" role="note" aria-label="需要你提供素材">
            <p className="ws-message-label">需要你提供素材</p>
            <p>{block.message}</p>
          </div>
        ) : (
          <p className="ws-message" lang="zh-Hant" role="note">
            {block.message}
          </p>
        ))}
      {block.supplied_material && !block.message && (
        <p className="quiet-note" lang="zh-Hant" role="note">
          {SUPPLIED_NOTE(block.supplied_material.title)}
        </p>
      )}
      {!view.printed && (
        <p className="quiet-note ws-not-printed" lang="zh-Hant">
          這個區塊目前沒有內容，印出與匯出時會略過；寫入題目或作答指示後就會出現在學習單上。
        </p>
      )}

      <SheetText
        label={`作答指示 ${name}`}
        polish={{ field: "instructions", block_id: block.id }}
        className="is-steps"
        note={{ block_id: block.id, field: "instructions", onNote: setDraft }}
        value={block.instructions}
        placeholder="給學生的英文作答指示"
        disabled={locked}
        onChange={(instructions) => patch((b) => ({ ...b, instructions }))}
      />
      <PrintedAs text={printedAs(block.instructions)} />

      {(block.image_slots ?? []).map((slot) => {
        const live = ws.state?.images?.slots.find((s) => s.slot_id === slot.id);
        const id = ws.state?.id;
        if (id === undefined) return null;
        return (
          <SlotPicture
            key={slot.id}
            worksheetId={id}
            name={name}
            teacher
            view={{
              slotId: slot.id,
              // A slot without a picture row yet: an empty box for the teacher.
              status: live?.status ?? "skipped",
              imageId: live?.image_id ?? null,
              alt: slot.alt_en,
              caption: slot.caption,
              aiGenerated: live?.status === "done" && live.source === "generated",
              purpose: slot.purpose_zh,
              message: live?.message ?? null,
              kind: slot.kind,
            }}
            actions={{
              worksheetId: id,
              images: ws.state?.images ?? null,
              onImages: ws.setImages,
              disabled: locked,
            }}
          />
        );
      })}

      {procedural.map((scaffold) => (
        <ScaffoldEditor
          key={scaffold.id} scaffold={scaffold} ws={ws} name={name}
          levels={levels} locked={locked} edits={edits} printedAs={printedAs}
        />
      ))}

      {!ws.state?.content.vocabulary_at_end && <WordTable ws={ws} block={block} name={name} level={level} locked={locked} />}
      <RestoreWordTable ws={ws} block={block} name={name} locked={locked} />

      {supports.map((scaffold) => (
        <ScaffoldEditor
          key={scaffold.id} scaffold={scaffold} ws={ws} name={name}
          levels={levels} locked={locked} edits={edits} printedAs={printedAs}
        />
      ))}

      <RestoreScaffolds block={block} name={name} locked={locked} edits={edits} />

      {showAnswers && !teacher && (
        <p className="ws-answer-note" lang="zh-Hant" role="note">
          參考答案（只有你看得到）：印出與匯出的學生版不含這些答案。
        </p>
      )}
      <ol className="ws-items" id={answersId}>
        {shownItems.map((row) => (
          <ItemEditor
            ws={ws}
            key={row.item.id} row={row} blockId={block.id} level={level} levels={levels}
            locked={locked} editorLocked={editorLocked} showAnswers={showAnswers}
            differentiated={ws.state?.content.differentiated_from !== undefined}
            sorting={block.word_step === "sorting"}
            supportMemory={supportMemory} edits={edits} promptPrintedAs={promptPrintedAs} setDraft={setDraft}
          />
        ))}
      </ol>
      <p className="ws-add" lang="zh-Hant">
        <button
          type="button"
          className="text-link is-plain"
          disabled={locked}
          // While filtering, a new item starts at the level shown, so it does not vanish.
          onClick={() =>
            patch((b) => ({
              ...b,
              items: [...b.items, { ...newItem(levels, tiered), bloom: isBloom(filter) ? filter : null }],
            }))
          }
        >
          加一題
        </button>
      </p>

      <GlossaryBox
        glosses={(block.glosses ?? []).filter((g) => g.levels.includes(level))}
        name={name}
        disabled={locked}
        onRemove={(word) =>
          patch((b) => ({
            ...b,
            glosses: (b.glosses ?? [])
              .map((g) => (g.word === word ? { ...g, levels: g.levels.filter((l) => l !== level) } : g))
              .filter((g) => g.levels.length > 0),
          }))
        }
      />
      {teacher && (
        <div className="ws-answer ws-notes" lang="zh-Hant">
          <div className="ws-answer-row">
            <span>教師備註</span>
            <SheetText
              label={`教師備註 ${name}`}
              lang="zh-Hant"
              value={block.teacher_notes}
              disabled={locked}
              onChange={(teacher_notes) => patch((b) => ({ ...b, teacher_notes }))}
            />
          </div>
        </div>
      )}
    </section>
  );
}
