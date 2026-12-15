import { useEffect, useRef, useState } from "react";
import type { WsItem, WsLevel } from "../../api/types";
import {
  ANSWER_FORMATS,
  TIERED_FORMATS,
  frameShown,
  hintLabel,
  hintLevel,
  withAnswerFormat,
} from "../../lib/worksheet";
import type { SheetSelection } from "../../lib/blockRevise";
import { BloomSelect } from "./Bloom";
import { ChoicesArea, WritingArea, promptPlaceholder } from "./ItemAnswer";
import { SheetText } from "./SheetText";
import { OrganizerEditor } from "./Organizer";
import { printedOrganizer } from "../../lib/organizer";
import type { SheetItem } from "../../lib/worksheet";
import type { BlockPatch } from "./blockPatch";
import { LevelChips } from "./LevelChips";
import { PrintedAs } from "./PrintedAs";
import { TierEditor, type SupportMemory } from "./TierEditor";

export function ItemEditor({
  row: { item, no, lines }, blockId, level, levels, locked, editorLocked, showAnswers,
  supportMemory, edits: { patch, patchItem, patchTier }, promptPrintedAs, setDraft,
}: {
  row: SheetItem;
  blockId: string;
  level: WsLevel;
  levels: WsLevel[];
  locked: boolean;
  editorLocked: boolean;
  showAnswers: boolean;
  supportMemory: SupportMemory;
  edits: BlockPatch;
  promptPrintedAs: (text: string) => string | null;
  setDraft: (selection: SheetSelection) => void;
}) {
  const tier = item.tiers?.find((t) => t.level === level);
  const differentiated = (item.tiers ?? []).length > 0;
  // A 差異化學習單 question takes the open formats only (its support goes with them).
  const formats: readonly string[] = differentiated
    ? [...TIERED_FORMATS, ...(item.answer_format && !TIERED_FORMATS.some((f) => f === item.answer_format) ? [item.answer_format] : [])]
    : ANSWER_FORMATS;
  // The hint prints in the lowest of the worksheet's versions (基礎版 when there is one). An
  // empty one is offered where 基礎版 is; a written one shows wherever it is, saying where it
  // prints (or that it cannot).
  const hintPrints = item.levels.includes(hintLevel(levels));
  const hint = item.hint ?? "";
  const hintTitle = hintLabel(levels, item.levels);
  const changeItem = (change: (it: WsItem) => WsItem) => patchItem(item.id, change);
  // The question's own sentence frame: offered under every question where it prints (every
  // question is shared aloud, issue #272).
  const frame = item.frame ?? "";
  const framePrints = frameShown(level, levels);
  const frameLabel = framePrints ? "句型框架" : "句型框架（這個版本不印）";
  // The row stays open once she opens it or types in it, so clearing a frame to rewrite it does not
  // take the box away mid-edit; only 刪除 closes it.
  const [frameOpen, setFrameOpen] = useState(false);
  const focusFrame = useRef(false);
  const frameRow = useRef<HTMLDivElement>(null);
  const hasFrame = frame.trim() !== "";
  // An empty frame takes no room: 「＋ 加句型框架」 opens the box (#573).
  const showFrame = !tier && (hasFrame || frameOpen);
  const offerFrame = !tier && framePrints && !hasFrame && !frameOpen;
  useEffect(() => {
    if (!frameOpen || !focusFrame.current) return;
    focusFrame.current = false;
    frameRow.current?.querySelector("textarea")?.focus();
  }, [frameOpen]);
  const organizer = printedOrganizer(item);
  return (
    <li value={no}>
      <SheetText
        label={`題目 ${no}`}
        polish={{ field: "prompt", block_id: blockId, item_id: item.id }}
        note={{ block_id: blockId, field: "item", item_id: item.id, onNote: setDraft }}
        value={item.prompt}
        placeholder={promptPlaceholder(item.answer_format)}
        disabled={locked}
        onChange={(prompt) => changeItem((it) => ({ ...it, prompt }))}
      />
      <PrintedAs text={promptPrintedAs(item.prompt)} />
      <ChoicesArea item={item} no={no} disabled={locked} onChange={changeItem} />
      {tier ? (
        <TierEditor
          itemId={item.id}
          tier={tier}
          no={no}
          level={level}
          teacher={showAnswers}
          disabled={locked}
          memory={supportMemory}
          onChange={(change) => patchTier(item.id, level, change)}
        />
      ) : (
        ((hintPrints && levels.includes("basic")) || hint.trim() !== "") && (
          <div className="ws-hint" lang="zh-Hant">
            <span>{hintTitle}</span>
            <SheetText
              label={`${hintTitle} ${no}`}
              polish={{ field: "item_support", kind: "hint", block_id: blockId, item_id: item.id }}
              note={{ block_id: blockId, field: "item", item_id: item.id, offsets: false, onNote: setDraft }}
              value={hint}
              placeholder="給需要的學生的英文提示：去哪裡找、注意什麼"
              disabled={locked}
              onChange={(text) => changeItem((it) => ({ ...it, hint: text }))}
            />
          </div>
        )
      )}
      {showFrame && (
        <div ref={frameRow} className="ws-hint ws-frame" lang="zh-Hant">
          <span>{frameLabel}</span>
          <SheetText
            label={`${frameLabel} ${no}`}
            polish={{ field: "item_support", kind: "frame", block_id: blockId, item_id: item.id }}
              note={{ block_id: blockId, field: "item", item_id: item.id, offsets: false, onNote: setDraft }}
            value={frame}
            placeholder="例：Hello, everyone. My answer is ___ because ___. Thank you."
            disabled={locked}
            onChange={(text) => {
              setFrameOpen(true);
              changeItem((it) => ({ ...it, frame: text }));
            }}
          />
          {frame.trim() !== "" && (
            <button
              type="button"
              className="text-link is-plain"
              disabled={locked}
              aria-label={`刪除句型框架 ${no}`}
              onClick={() => {
                changeItem((it) => ({ ...it, frame: "" }));
                setFrameOpen(false);
              }}
            >
              刪除
            </button>
          )}
        </div>
      )}
      {offerFrame && (
        <p className="ws-add-frame-row">
          <button
            type="button"
            className="text-link is-plain ws-add-frame"
            disabled={locked}
            aria-label={`加句型框架 ${no}`}
            lang="zh-Hant"
            onClick={() => {
              focusFrame.current = true;
              setFrameOpen(true);
            }}
          >
            ＋ 加句型框架
          </button>
        </p>
      )}
      {/* 圖像組織 with an organizer: the chart, edited in place; every other format (and an
          organizer question without one, which prints a box) answers as ItemAnswer draws it. */}
      {organizer ? (
        <OrganizerEditor
          org={organizer}
          no={no}
          level={level}
          levels={levels}
          perVersion={differentiated}
          teacher={showAnswers}
          disabled={locked}
          onChange={(org) => changeItem((it) => ({ ...it, organizer: org }))}
        />
      ) : (
        <WritingArea item={item} no={no} lines={lines} disabled={locked} onChange={changeItem} />
      )}
      {showAnswers && (
        <div className="ws-answer" lang="zh-Hant">
          {/* A 差異化學習單 question has its answer per version (in TierEditor). */}
          {!tier && (
            <div className="ws-answer-row">
              <span>參考答案</span>
              <SheetText
                label={`參考答案 ${no}`}
                  note={{ block_id: blockId, field: "item", item_id: item.id, offsets: false, onNote: setDraft }}
                value={item.answer}
                disabled={locked}
                onChange={(answer) => changeItem((it) => ({ ...it, answer }))}
              />
            </div>
          )}
          <div className="ws-answer-row">
            <span>依據（教材原文）</span>
            <SheetText
              label={`依據 ${no}`}
              note={{ block_id: blockId, field: "item", item_id: item.id, offsets: false, onNote: setDraft }}
              value={item.evidence}
              disabled={locked}
              onChange={(evidence) => changeItem((it) => ({ ...it, evidence }))}
            />
          </div>
        </div>
      )}
      <p className="ws-item-tools" lang="zh-Hant">
        <label>
          <span className="sr-only">作答方式 {no}</span>
          <select
            className="is-small"
            aria-label={`作答方式 ${no}`}
            value={item.answer_format ?? ""}
            disabled={locked}
            onChange={(e) => changeItem((it) => withAnswerFormat(it, e.target.value === "" ? null : e.target.value))}
          >
            {(!differentiated || item.answer_format === null) && <option value="">未指定</option>}
            {formats.map((f) => (
              <option key={f} value={f}>
                {f}
              </option>
            ))}
          </select>
        </label>
        <BloomSelect
          label={`Bloom 層次 ${no}`}
          value={item.bloom}
          disabled={locked}
          onChange={(bloom) => changeItem((it) => ({ ...it, bloom }))}
        />
        <LevelChips
          name={`題目 ${no} `}
          all={levels}
          value={item.levels}
          disabled={locked}
          onChange={(next) => changeItem((it) => ({ ...it, levels: next }))}
        />
        <span className="ws-item-actions">
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`註記題目 ${no}`}
            disabled={editorLocked}
            onClick={() => setDraft({ block_id: blockId, field: "item", item_id: item.id, quote: "" })}
          >
            註記
          </button>
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`刪除題目 ${no}`}
            disabled={locked}
            onClick={() => patch((b) => ({ ...b, items: b.items.filter((it) => it.id !== item.id) }))}
          >
            刪除
          </button>
        </span>
      </p>
    </li>
  );
}
