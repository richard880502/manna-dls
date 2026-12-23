import type { WsItem, WsItemTier, WsLevel } from "../../api/types";
import {
  ANSWER_FORMATS,
  LEVEL_LABEL,
  TIERED_FORMATS,
  madeTier,
  versionOptions,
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
import { QuestionHelp } from "./QuestionHelp";
import { TierEditor, type SupportMemory } from "./TierEditor";
import { VersionHelp } from "./VersionHelp";

export function ItemEditor({
  row: { item, no, lines }, blockId, level, levels, locked, editorLocked, showAnswers,
  differentiated, sorting, supportMemory, edits: { patch, patchItem, patchTier }, promptPrintedAs, setDraft,
}: {
  row: SheetItem;
  blockId: string;
  level: WsLevel;
  levels: WsLevel[];
  locked: boolean;
  editorLocked: boolean;
  showAnswers: boolean;
  /** The 差異化學習單 button made this sheet's versions: a question without a part prints as 一般版. */
  differentiated: boolean;
  /** 分類 of a 單字學習單: its table has groups as columns and needs no row labels. */
  sorting: boolean;
  supportMemory: SupportMemory;
  edits: BlockPatch;
  promptPrintedAs: (text: string) => string | null;
  setDraft: (selection: SheetSelection) => void;
}) {
  const tier = item.tiers?.find((t) => t.level === level);
  const made = madeTier(item, level);
  const tiered = (item.tiers ?? []).length > 0;
  // A question with the old three-version support takes the open formats only (its support goes
  // with them).
  const openOnly = tiered && !(item.tiers ?? []).some((t) => madeTier(item, t.level));
  const formats: readonly string[] = openOnly
    ? [...TIERED_FORMATS, ...(item.answer_format && !TIERED_FORMATS.some((f) => f === item.answer_format) ? [item.answer_format] : [])]
    : ANSWER_FORMATS;
  const changeItem = (change: (it: WsItem) => WsItem) => patchItem(item.id, change);
  const changeTier = (change: (t: WsItemTier) => WsItemTier) => patchTier(item.id, level, change);
  // What this version prints: its own wording, else the question's.
  const prompt = made?.prompt ?? item.prompt;
  const organizer = printedOrganizer(item);
  return (
    <li value={no}>
      {made ? (
        // Notes and 潤飾 are for the question's own wording only.
        <SheetText
          label={`題目 ${no}`}
          value={prompt}
          placeholder={item.prompt || promptPlaceholder(item.answer_format)}
          disabled={locked}
          onChange={(text) => changeTier((t) => ({ ...t, prompt: text }))}
        />
      ) : (
        <SheetText
          label={`題目 ${no}`}
          polish={{ field: "prompt", block_id: blockId, item_id: item.id }}
          note={{ block_id: blockId, field: "item", item_id: item.id, onNote: setDraft }}
          value={item.prompt}
          placeholder={promptPlaceholder(item.answer_format)}
          disabled={locked}
          onChange={(text) => changeItem((it) => ({ ...it, prompt: text }))}
        />
      )}
      <PrintedAs text={promptPrintedAs(prompt.trim() ? prompt : item.prompt)} />
      <ChoicesArea
        item={item}
        no={no}
        disabled={locked}
        onChange={changeItem}
        wording={
          made
            ? { options: versionOptions(item, made), onChange: (options) => changeTier((t) => ({ ...t, options })) }
            : undefined
        }
      />
      {made ? (
        <VersionHelp
          key={level}
          itemId={item.id}
          tier={made}
          no={no}
          level={level}
          disabled={locked}
          memory={supportMemory}
          onChange={changeTier}
        />
      ) : tier ? (
        <TierEditor
          itemId={item.id}
          tier={tier}
          no={no}
          level={level}
          teacher={showAnswers}
          disabled={locked}
          memory={supportMemory}
          onChange={changeTier}
        />
      ) : (
        <QuestionHelp
          item={item}
          no={no}
          blockId={blockId}
          level={level}
          levels={levels}
          differentiated={differentiated}
          disabled={locked}
          onChange={changeItem}
          setDraft={setDraft}
        />
      )}
      {/* 圖像組織 with an organizer: the chart, edited in place; every other format (and an
          organizer question without one, which prints a box) answers as ItemAnswer draws it. */}
      {organizer ? (
        <OrganizerEditor
          org={organizer}
          no={no}
          level={level}
          levels={levels}
          perVersion={tiered}
          teacher={showAnswers}
          disabled={locked}
          onChange={(org) => changeItem((it) => ({ ...it, organizer: org }))}
        />
      ) : (
        <WritingArea item={item} no={no} lines={lines} disabled={locked} sorting={sorting} onChange={changeItem} />
      )}
      {showAnswers && (
        <div className="ws-answer" lang="zh-Hant">
          {/* A version has its own answer (an old three-version one is edited in TierEditor). */}
          {made && (
            <div className="ws-answer-row">
              <span>參考答案（{LEVEL_LABEL[level]}）</span>
              <SheetText
                label={`參考答案 ${no}`}
                value={made.answer}
                disabled={locked}
                onChange={(answer) => changeTier((t) => ({ ...t, answer }))}
              />
            </div>
          )}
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
            {(!openOnly || item.answer_format === null) && <option value="">未指定</option>}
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
