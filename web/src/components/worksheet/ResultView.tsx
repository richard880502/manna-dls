import { useAutoGrow } from "../../lib/useAutoGrow";
import { useContext, useEffect, useId, useRef, useState } from "react";
import { SheetScaleContext } from "../prep/useSheetScale";
import type { WsAudience, WsBlock, WsLevel } from "../../api/types";
import {
  AUDIENCE_LABEL,
  BLOCK_KIND_LABEL,
  editedOrigin,
  firstShownLevel,
  levelWithCode,
  newBlock,
  newId,
  newItem,
  projectSheet,
  studentVersionName,
  versionCode,
} from "../../lib/worksheet";
import {
  BLOOM_LABEL,
  BLOOM_NONE_LABEL,
  isBloom,
  matchesFilter,
  tally,
  type BloomFilter,
} from "../../lib/bloom";
import { needsMaterial } from "../../lib/templates";
import { isDiscover } from "../../lib/pattern";
import { ErrorText } from "../common";
import { SynonymReview } from "./SynonymReview";
import { resolveReview } from "../../lib/worksheet/synonyms";
import { AddActivities } from "./AddActivities";
import { BloomDistribution } from "./Bloom";
import { SheetText } from "./SheetText";
import { LostNotes, useBlockRevise } from "./BlockRevise";
import { LessonLinkControls } from "./LessonLink";
import { PictureOutcome, RunOutcome, WorksheetRunProgress } from "./RunProgress";
import { SopSyncNotice } from "./SopSync";
import { VersionsRow } from "./VersionsRow";
import type { WorksheetController } from "./useWorksheet";
import { BlockSection, type BlockTarget } from "./BlockSection";
import type { SupportMemory } from "./TierEditor";
import { EndWordTables } from "./WordTables";

export type { BlockTarget } from "./BlockSection";

/** The file name for exports (the menu itself is in the workspace's toolbar). */
function ExportFilename({ ws, level }: { ws: WorksheetController; level: WsLevel }) {
  const code = versionCode(ws.state?.content.levels ?? [], level, ws.state?.content.student_order);
  const id = useId();
  const state = ws.state;
  if (!state) return null;
  return (
    <section className="ws-export" aria-label="匯出設定">
      {code && <p className="quiet-note">學生版印成「{studentVersionName(code)}」，不印程度名稱。</p>}
      <div className="ws-export-row">
        <label className="ws-filename" htmlFor={`${id}-fn`}>
          檔名
          <input id={`${id}-fn`} type="text" value={state.filename} onChange={(e) => ws.setFilename(e.target.value)} />
        </label>
      </div>
    </section>
  );
}

interface ResultViewProps {
  ws: WorksheetController;
  /** The version (程度) and the audience shown; the workspace's toolbar and dialogs follow the same ones. */
  level: WsLevel;
  onLevel: (level: WsLevel) => void;
  audience: WsAudience;
  /** Something else (a chat turn) is changing the worksheet: everything is read-only meanwhile. */
  frozen?: boolean;
  /** The AI call that made a block (for 有幫助／不合用); without it nothing is rated. */
  interactionOf?: (block: WsBlock) => number | null;
  /** Blocks Manna changed in the last chat turn: lit up for a moment. */
  highlight?: ReadonlySet<string>;
  /** The prep conversation's bottom bar revises one block: 改這一區 points it at the block. */
  blockTarget?: BlockTarget;
  /** Changes when the bottom bar started a block revision (its proposal is read again). */
  reviseReloadKey?: number;
}

const NO_BLOCKS: ReadonlySet<string> = new Set();
const NO_INTERACTION = () => null;
/** How long a block stays lit after Manna changed it (採用, a restored step). */
const FLASH_MS = 4000;

/**
 * The generated worksheet, edited in place: the version tabs and 差異化學習單, block tools,
 * quiet saving. Answers exist in the page only in the teacher view. The toolbar above it (audience,
 * display, export, history…) is the workspace's.
 */
export function ResultView({
  ws,
  level,
  onLevel,
  audience,
  frozen = false,
  interactionOf = NO_INTERACTION,
  highlight = NO_BLOCKS,
  blockTarget,
  reviseReloadKey,
}: ResultViewProps) {
  const sheetPanelId = useId();
  const state = ws.state;
  const levels = state?.content.levels ?? [];
  const [dragging, setDragging] = useState<string | null>(null);
  const [bloomFilter, setBloomFilter] = useState<BloomFilter>(null);
  // Blocks lit by what happened here (採用, 修改歷程), on top of the page's `highlight`.
  const [lit, setLit] = useState<ReadonlySet<string>>(NO_BLOCKS);
  useEffect(() => {
    if (lit.size === 0) return undefined;
    const timer = setTimeout(() => setLit(NO_BLOCKS), FLASH_MS);
    return () => clearTimeout(timer);
  }, [lit]);
  const flash = (ids: string[]) => setLit(new Set(ids));
  // 逐區修改與註記: saved first; 採用 hands back the worksheet with the new version.
  const revise = useBlockRevise(state && !state.running ? state.id : null, {
    beforeAction: ws.flush,
    reloadKey: reviseReloadKey,
    onApplied: (done) => {
      ws.adopt(done.worksheet);
      flash([done.proposal.block_id]);
    },
    versionNo: state?.version_no ?? null,
    onUndone: (next) => {
      ws.adopt(next);
      setLit(NO_BLOCKS);
    },
  });
  const [supportMemory] = useState<SupportMemory>(() => new Map());

  // The selected tab must be one of this worksheet's versions (they can change after a new run).
  const current: WsLevel = levels.includes(level) ? level : firstShownLevel(levels);

  if (!state) return null;
  const { content } = state;
  const locked = state.running || ws.busy || revise.busy || frozen;
  const sheet = projectSheet(content, current, audience);
  const views = new Map(sheet.blocks.map((b) => [b.block.id, b]));
  const needsCount = content.blocks.filter((b) => b.enabled && needsMaterial(b.message)).length;
  // The distribution of what this version prints. A filter on a level with nothing left is off.
  const bloomTally = tally(sheet.blocks.flatMap((b) => b.items.map(({ item }) => item)));
  const tagged = bloomTally.total - bloomTally.none;
  const filterCount =
    bloomFilter === null ? 0 : bloomFilter === "none" ? bloomTally.none : bloomTally.counts[bloomFilter];
  const filter: BloomFilter = filterCount > 0 ? bloomFilter : null;
  // A sheet made the old way, with support in three versions: a new question gets its part in each.
  // One made by the 差異化學習單 button gets none, and prints the 一般版 in every version (#632).
  const tiered =
    content.differentiated_from === undefined && content.blocks.some((b) => b.items.some((i) => (i.tiers ?? []).length > 0));
  // Keep switched-off lines, but omit blocks assigned to other versions. The reorder controls
  // move past the neighbouring block that is actually shown.
  const drawn = content.blocks
    .map((block, index) => ({ block, index, view: views.get(block.id) }))
    .filter(({ block, view }) =>
      (view || !block.enabled) &&
      (filter === null || view?.items.some(({ item }) => matchesFilter(item.bloom, filter))),
    );
  // T9: the student sheet prints only a neutral code; the screen names the level with it (#538).
  const code = versionCode(levels, current, state?.content.student_order);
  const sheetName = `${levelWithCode(current, code)} ${AUDIENCE_LABEL[audience]}`;

  return (
    <div className="ws-result">
      <SopSyncNotice ws={ws} />

      <VersionsRow ws={ws} level={current} onLevel={onLevel} panelId={sheetPanelId} locked={locked} />

      <WorksheetRunProgress state={state} onCancelled={() => void ws.refresh()} />
      {!state.running && <RunOutcome jobs={state.jobs} context={false} />}
      {!state.running && <PictureOutcome state={state} labels={new Map(sheet.blocks.map((b) => [b.block.id, b.label]))} />}
      <ErrorText message={ws.actionError} />

      {audience === "teacher" && content.class_design && (
        <p className="ws-bloom-line">設計理由：{content.class_design.reason_zh}</p>
      )}
      <LostNotes ctl={revise} />
      {needsCount > 0 && (
        <p className="ws-needs-summary" role="note">
          有 {needsCount} 個區塊需要你提供素材（影片、錄音、圖片或另一篇文章）。Manna 不會自己編造，請在發給學生前補上。
        </p>
      )}
      {content.notices.length > 0 && (
        <ul className="ws-made-notes" aria-label="產生時的提醒">
          {content.notices.map((n) => (
            <li key={n}>{n}</li>
          ))}
        </ul>
      )}

      {tagged > 0 && (
        <section className="ws-bloom" aria-label="Bloom 層次">
          <p className="ws-sub">
            Bloom 層次：{levels.length > 1 ? levelWithCode(current, code) : ""}共 {bloomTally.total} 題
          </p>
          <BloomDistribution tally={bloomTally} filter={filter} onFilter={setBloomFilter} />
          {filter !== null && (
            <p className="quiet-note" role="status">
              只顯示「{filter === "none" ? BLOOM_NONE_LABEL : BLOOM_LABEL[filter]}」的題目（{filterCount} 題）。按「全部」看全部。
            </p>
          )}
        </section>
      )}

      <article id={sheetPanelId} className={audience === "student" ? "ws is-student" : "ws"} lang="en" aria-label={sheetName}>
        <SheetTitle value={state.title} onChange={ws.setTitle} />
        <p className="ws-meta">
          <span>Class ______</span>
          <span>No. ______</span>
          <span>Name ____________</span>
          {code && <span className="ws-version">{studentVersionName(code)}</span>}
        </p>

        {/* 自己找規則: the teacher version only, whatever 顯示學習目標 says. */}
        {(isDiscover(content, state.settings) ? audience === "teacher" : content.show_objectives) && (
          <section className="ws-block ws-objectives" aria-label="學習目標">
            <h3>Today I can …</h3>
            <ol>
              {content.objectives.map((o, i) => (
                <li key={o.id}>
                  <SheetText
                    label={`學習目標 ${i + 1}`}
                    polish={{ field: "objective", objective_id: o.id }}
                    value={o.student_facing_en}
                    hideICan
                    placeholder={o.text || "…"}
                    disabled={locked}
                    onChange={(text) =>
                      ws.setContent((c) => ({
                        ...c,
                        objectives: c.objectives.map((x) =>
                          x.id === o.id ? { ...x, student_facing_en: text, origin: editedOrigin(x.origin) } : x,
                        ),
                      }))
                    }
                  />
                  <button
                    type="button"
                    className="text-link is-plain"
                    lang="zh-Hant"
                    aria-label={`刪除學習目標 ${i + 1}`}
                    disabled={locked}
                    onClick={() =>
                      ws.setContent((c) => ({ ...c, objectives: c.objectives.filter((x) => x.id !== o.id) }))
                    }
                  >
                    刪除
                  </button>
                </li>
              ))}
            </ol>
            <p className="ws-add" lang="zh-Hant">
              <button
                type="button"
                className="text-link is-plain"
                disabled={locked}
                onClick={() =>
                  ws.setContent((c) => ({
                    ...c,
                    objectives: [
                      ...c.objectives,
                      { id: newId("o"), type: "content", text: "", student_facing_en: "", origin: "teacher", sop_id: null },
                    ],
                  }))
                }
              >
                加一項目標
              </button>
            </p>
          </section>
        )}

        {drawn.map(({ block, index, view }, position) => {
          if (block.synonym_review && block.word_step === "synonyms") {
            return (
              <SynonymReview
                key={`${block.id}-review`}
                block={block}
                levels={content.levels}
                locked={locked}
                onApply={(next: WsBlock) => {
                  ws.setContent((c) => ({
                    ...c,
                    blocks: resolveReview(c.blocks, block.id, next),
                  }));
                }}
                onSkip={() => {
                  ws.setContent((c) => ({
                    ...c,
                    blocks: resolveReview(c.blocks, block.id, null),
                  }));
                }}
              />
            );
          }
          if (!view) {
            const name = BLOCK_KIND_LABEL[block.kind];
            return (
              <section key={block.id} className="ws-block is-off" aria-label={`區塊 ${name}（已關掉）`} lang="zh-Hant">
                <p className="quiet-note">
                  {name}已關掉，不會印出。內容還留著。
                  <button
                    type="button"
                    className="text-link is-plain"
                    disabled={locked}
                    onClick={() =>
                      ws.setContent((c) => ({
                        ...c,
                        blocks: c.blocks.map((b) => (b.id === block.id ? { ...b, enabled: true } : b)),
                      }))
                    }
                  >
                    加回{block.kind === "exit_ticket" ? ` ${name}` : name}
                  </button>
                </p>
              </section>
            );
          }
          return (
            <BlockSection
              key={block.id}
              ws={ws}
              view={view}
              level={current}
              index={index}
              upTo={drawn[position - 1]?.index ?? null}
              downTo={drawn[position + 1]?.index ?? null}
              audience={audience}
              locked={locked}
              dragging={dragging}
              setDragging={setDragging}
              filter={filter}
              revise={revise}
              tiered={tiered}
              supportMemory={supportMemory}
              interactionOf={interactionOf}
              ratingNo={sheet.blocks.indexOf(view) + 1}
              changed={highlight.has(block.id) || lit.has(block.id)}
              blockTarget={blockTarget}
              targeted={blockTarget?.blockId === block.id}
              flash={flash}
            />
          );
        })}

        {content.vocabulary_at_end && filter === null && (
          <EndWordTables ws={ws} views={sheet.blocks} level={current} locked={locked} />
        )}

        <p className="ws-add" lang="zh-Hant">
          <button
            type="button"
            className="text-link is-plain"
            disabled={locked}
            onClick={() =>
              ws.setContent((c) => {
                const exit = c.blocks.findIndex((b) => b.kind === "exit_ticket");
                // Its question has its versions (差異化學習單) and, while filtering, the level shown,
                // so the new block does not vanish behind the filter.
                const added = {
                  ...newBlock(c.levels),
                  items: [{ ...newItem(c.levels, tiered), bloom: isBloom(filter) ? filter : null }],
                };
                const blocks = [...c.blocks];
                blocks.splice(exit < 0 ? blocks.length : exit, 0, added);
                return { ...c, blocks };
              })
            }
          >
            加一個區塊
          </button>
        </p>
      </article>

      <AddActivities ws={ws} locked={locked} />
      <ExportFilename ws={ws} level={current} />
      <LessonLinkControls ws={ws} />
    </div>
  );
}

/**
 * The title on the sheet. It wraps the way the printed title does: a one-line field cut long titles
 * off at the pane's edge. Still one line of text: Enter adds no line break, and a pasted one becomes a
 * space. The height follows the text and the pane's width (the divider and the folded chat change it).
 */
function SheetTitle({ value, onChange }: { value: string; onChange: (title: string) => void }) {
  const ref = useRef<HTMLTextAreaElement>(null);
  useAutoGrow(ref, value, { refitOnWidthChange: true, refitKey: useContext(SheetScaleContext) });
  return (
    <textarea
      ref={ref}
      className="ws-title"
      rows={1}
      aria-label="學習單標題"
      value={value}
      onChange={(e) => onChange(e.target.value.replace(/\s*\n\s*/g, " "))}
      onKeyDown={(e) => {
        // Not while an input method is composing: its Enter picks the characters.
        if (e.key === "Enter" && !e.nativeEvent.isComposing) e.preventDefault();
      }}
    />
  );
}
