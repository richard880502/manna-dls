// Where a question is answered on the sheet, by its 作答方式 (§5.3), drawn the way the printed
// sheet draws it (api/src/worksheet/export/): the choices of 選擇題／是非題／配對題, the table of
// 表格整理, the box of 圖像組織 (its chart, when it has one, is Organizer.tsx's) and the writing lines of 簡答題／段落寫作. Everything the teacher
// can change here is part of the question and saved with it.
import type { WsItem, WsItemTable } from "../../api/types";
import {
  MAX_TABLE_COLUMNS,
  MAX_TABLE_ROWS,
  hasRowLabels,
  namedColumns,
  optionLabel,
  tableOf,
  usesChoices,
} from "../../lib/worksheet";
import { organizerFor } from "../../lib/organizer";
import { SheetText } from "./SheetText";

type ItemChange = (change: (it: WsItem) => WsItem) => void;

const MAX_OPTIONS = 12;
const letter = (i: number) => String.fromCharCode(65 + (i % 26));

/** What the prompt field says while it is empty: what this format asks for. */
const PROMPT_PLACEHOLDER: Record<string, string> = {
  填空題: "給學生的英文句子，用 ______ 標出要填的地方",
  選擇題: "給學生的英文題目（學生選一個答案）",
  是非題: "給學生判斷對錯的英文敘述",
  配對題: "要配對的英文項目：1. …  2. …  3. …",
  簡答題: "給學生的英文題目",
  表格整理: "給學生的英文作答指示：表格有哪幾欄、每一列要寫什麼",
  圖像組織: "給學生的英文作答指示：要畫或填什麼",
  段落寫作: "給學生的英文寫作題目",
};
/** What a question's empty field asks for, in Chinese (issue #543); never printed. */
export const promptPlaceholder = (format: string | null) => (format && PROMPT_PLACEHOLDER[format]) || "給學生的英文題目";

/**
 * The choices under a question, printed (A), (B), …: edited one by one, for the formats that use
 * them. A format that does not keeps them unprinted, and says so; a 是非題 says what it set aside.
 */
export function ChoicesArea({
  showAnswers,
  item,
  no,
  disabled,
  onChange,
  wording,
}: {
  showAnswers?: boolean;
  item: WsItem;
  no: number;
  disabled: boolean;
  onChange: ItemChange;
  /** A version's own wording of the choices: same count and order, none added or removed (#632). */
  wording?: { options: string[]; onChange: (options: string[]) => void };
}) {
  const format = item.answer_format;
  const kept = item.kept_options ?? [];
  const keptNote = kept.length > 0 && (
    <p className="quiet-note ws-kept" lang="zh-Hant">
      改成是非題前的 {kept.length} 個選項先收起來了（不會印出）；改回選擇題或配對題就會放回來。
    </p>
  );
  if (!usesChoices(format) || (format === null && item.options.length === 0)) {
    if (wording) return null;
    const hidden = item.options.filter((o) => o.trim() !== "");
    return (
      <>
        {hidden.length > 0 && (
          <p className="quiet-note ws-kept" lang="zh-Hant">
            這題原本的 {hidden.length} 個選項還留著，{format ?? "這個作答方式"}不會印出；改回選擇題、是非題或配對題就會出現。
            <button
              type="button"
              className="text-link is-plain"
              disabled={disabled}
              onClick={() => onChange((it) => ({ ...it, options: [], suggested_option_indices: [] }))}
            >
              刪掉這些選項
            </button>
          </p>
        )}
        {keptNote}
      </>
    );
  }
  const shown = wording?.options ?? item.options;
  const setOptions = (options: string[]) => (wording ? wording.onChange(options) : onChange((it) => ({ ...it, options })));
  // The versions' wording goes with the choice it rewords, or it would move to the next one.
  const remove = (i: number) =>
    onChange((it) => {
      const without = (list: string[]) => list.filter((_, j) => j !== i);
      const tiers = it.tiers?.map((t) =>
        t.options?.length === it.options.length ? { ...t, options: without(t.options) } : t,
      );
      return {
        ...it, options: without(it.options), ...(tiers ? { tiers } : {}),
        answer: format === "選擇題" && it.answer === it.options[i] ? "" : it.answer,
        suggested_option_indices: it.suggested_option_indices?.filter((j) => j !== i).map((j) => j > i ? j - 1 : j),
      };
    });
  return (
    <div className="ws-choices" role="group" aria-label={`選項 ${no}`}>
      <ol>
        {shown.map((o, i) => (
          // oxlint-disable-next-line react/no-array-index-key -- plain strings, edited in place
          <li key={i}>
            <span className="ws-choice-letter" aria-hidden="true">
              {optionLabel(i)}{showAnswers && !wording && format === "選擇題" && o && o === item.answer ? " ✓" : ""}
            </span>
            <SheetText
              label={`選項 ${letter(i)}（題目 ${no}）`}
              value={o}
              placeholder={(wording && item.options[i]) || `選項 ${letter(i)}（英文）`}
              disabled={disabled}
              onChange={(text) => {
                const options = shown.map((x, j) => (j === i ? text : x));
                if (wording) return wording.onChange(options);
                onChange((it) => ({
                  ...it, options,
                  answer: format === "選擇題" && o && it.answer === o ? text : it.answer,
                  suggested_option_indices: it.suggested_option_indices?.filter((j) => j !== i),
                }));
              }}
            />
            {!wording && (
              <button
                type="button"
                className="text-link is-plain"
                lang="zh-Hant"
                aria-label={`刪除選項 ${letter(i)}（題目 ${no}）`}
                disabled={disabled}
                onClick={() => remove(i)}
              >
                刪除
              </button>
            )}
          </li>
        ))}
      </ol>
      {!wording && (
        <p className="ws-add" lang="zh-Hant">
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`加一個選項（題目 ${no}）`}
            disabled={disabled || item.options.length >= MAX_OPTIONS}
            onClick={() => setOptions([...item.options, ""])}
          >
            加一個選項
          </button>
        </p>
      )}
      {!wording && keptNote}
    </div>
  );
}

/**
 * 表格整理: the table students fill in, with its headings and row labels editable and its size
 * adjustable. The headings name what is compared and the row labels what each row asks for
 * (a first column, printed under an empty corner); a heading left empty or still 「Column 1」 does not
 * print, and says so here.
 */
function TableArea({
  item,
  no,
  disabled,
  sorting,
  onChange,
}: {
  item: WsItem;
  no: number;
  disabled: boolean;
  sorting: boolean;
  onChange: ItemChange;
}) {
  const t = tableOf(item);
  const fromPrompt = !item.table && namedColumns(item.prompt) !== null;
  const set = (next: WsItemTable) => onChange((it) => ({ ...it, table: next }));
  const cols = t.columns.length;
  const labelled = hasRowLabels(t);
  const labels = Array.from({ length: t.rows }, (_, r) => t.row_labels?.[r] ?? "");
  const blankHeading = t.columns.some((c) => c.trim() === "");
  const setRows = (rows: number) =>
    set({ ...t, rows, ...(labelled ? { row_labels: Array.from({ length: rows }, (_, r) => t.row_labels?.[r] ?? "") } : {}) });
  return (
    <div className="ws-answer-table">
      <table aria-label={`作答表格 ${no}`}>
        <thead>
          <tr>
            {labelled && (
              // The heading over the row labels (usually empty: the labels say what each row is).
              <th scope="col" className="ws-table-corner">
                <SheetText
                  label={`列標籤的欄名（題目 ${no}）`}
                  value={t.label_heading ?? ""}
                  placeholder="（可留白）"
                  disabled={disabled}
                  onChange={(text) => set({ ...t, label_heading: text })}
                />
              </th>
            )}
            {t.columns.map((c, i) => (
              // oxlint-disable-next-line react/no-array-index-key -- columns are plain strings in order
              <th key={i} scope="col">
                <SheetText
                  label={`欄名 ${i + 1}（題目 ${no}）`}
                  value={c}
                  placeholder="寫上要比較的事物"
                  disabled={disabled}
                  onChange={(text) => set({ ...t, columns: t.columns.map((x, j) => (j === i ? text : x)) })}
                />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: t.rows }, (_, r) => (
            // oxlint-disable-next-line react/no-array-index-key -- rows to write in
            <tr key={r}>
              {labelled && (
                <th scope="row">
                  <SheetText
                    label={`列標籤 ${r + 1}（題目 ${no}）`}
                    value={labels[r] ?? ""}
                    placeholder="這一列要寫什麼"
                    disabled={disabled}
                    onChange={(text) => set({ ...t, row_labels: labels.map((x, j) => (j === r ? text : x)) })}
                  />
                </th>
              )}
              {t.columns.map((_, c) => (
                // oxlint-disable-next-line react/no-array-index-key, jsx-a11y/control-has-associated-label -- empty cells the students write in
                <td key={c} />
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <p className="ws-table-tools" lang="zh-Hant">
        <span>
          {cols} 欄 × {t.rows} 列
        </span>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`加一欄（題目 ${no}）`}
          disabled={disabled || cols >= MAX_TABLE_COLUMNS}
          onClick={() => set({ ...t, columns: [...t.columns, ""] })}
        >
          加一欄
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`少一欄（題目 ${no}）`}
          disabled={disabled || cols <= 1}
          onClick={() => set({ ...t, columns: t.columns.slice(0, -1) })}
        >
          少一欄
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`加一列（題目 ${no}）`}
          disabled={disabled || t.rows >= MAX_TABLE_ROWS}
          onClick={() => setRows(t.rows + 1)}
        >
          加一列
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`少一列（題目 ${no}）`}
          disabled={disabled || t.rows <= 1}
          onClick={() => setRows(t.rows - 1)}
        >
          少一列
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={labelled ? `拿掉列標籤（題目 ${no}）` : `加列標籤（題目 ${no}）`}
          disabled={disabled}
          onClick={() => set({ ...t, row_labels: labelled ? [] : Array.from({ length: t.rows }, () => "") })}
        >
          {labelled ? "拿掉列標籤" : "加列標籤"}
        </button>
        {fromPrompt && !blankHeading && <span className="quiet-note">欄名取自題目；改了欄名就照你的。</span>}
      </p>
      {blankHeading && (
        <p className="ws-table-warning" role="note" lang="zh-Hant">
          有欄名還是空白（沒有填的欄名不會印出）：請寫上這一欄要比較的事物，學生才知道要比什麼。
        </p>
      )}
      {!labelled && cols === 2 && !sorting && (
        <p className="ws-table-warning" role="note" lang="zh-Hant">
          還沒有列標籤：兩欄的表格通常要說明每一列比什麼（例如 Claim、Supporting detail），可以按「加列標籤」。
        </p>
      )}
    </div>
  );
}

/**
 * The room to answer under a question (and its support): the table of 表格整理, the box of
 * 圖像組織 without an organizer (with the way to make it a chart), else `lines` writing lines (none for the formats answered on the choices or in the
 * blanks).
 */
export function WritingArea({
  item,
  no,
  lines,
  disabled,
  sorting = false,
  onChange,
}: {
  item: WsItem;
  no: number;
  lines: number;
  disabled: boolean;
  /** The table sorts words into groups: no hint about row labels. */
  sorting?: boolean;
  onChange: ItemChange;
}) {
  if (item.answer_format === "表格整理") return <TableArea item={item} no={no} disabled={disabled} sorting={sorting} onChange={onChange} />;
  if (item.answer_format === "圖像組織") {
    // A question with an organizer is drawn by OrganizerEditor instead; one without (made before
    // organizers) prints this box until the teacher turns it into a chart.
    return (
      <>
        <div className="ws-organizer" role="img" aria-label={`圖像組織作答框 ${no}`} />
        <p className="ws-org-missing" lang="zh-Hant">
          這一題印成空白方框。
          <button
            type="button"
            className="text-link is-plain"
            disabled={disabled}
            onClick={() => onChange((it) => ({ ...it, organizer: organizerFor(it.prompt) }))}
          >
            改成圖表
          </button>
        </p>
      </>
    );
  }
  if (lines === 0) return null;
  return (
    <div className="ws-lines" role="img" aria-label={`作答線 ${no}：${lines} 行`}>
      {Array.from({ length: lines }, (_, i) => (
        <span key={i} className="ws-line" />
      ))}
    </div>
  );
}
