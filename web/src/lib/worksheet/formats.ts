import type {
  WsItem,
} from "../../api/types";
import { withOrganizerFor } from "../organizer";

// ---------------------------------------------------------------- answer formats (§5.3)

/** The formats that print their `options` (the server's `uses_choices`); a question without a
 * format (older data) prints them too. Every other format keeps them, unprinted. */
const CHOICE_FORMATS = new Set(["選擇題", "是非題", "配對題"]);
export const usesChoices = (format: string | null) => format === null || CHOICE_FORMATS.has(format);

/** The label printed before the `index`-th choice: 「(A)」「(B)」… (DOCX, PDF, the editor and the
 * preview all print it; options are stored without it). The server's `option_label`. */
export const optionLabel = (index: number) => `(${String.fromCharCode(65 + (index % 26))})`;

/**
 * A letter label at the start of a choice the model (or a teacher) wrote: 「(A) …」「（A）…」, 「A. …」
 * 「A) …」「A: …」 (a space after these) or 「A．…」「A、…」「A：…」. The server uses the same pattern
 * (`OPTION_LABEL` in api/src/worksheet/assemble/labels.rs).
 */
const OPTION_LABEL =
  /^[ \t]*(?:[(（][ \t]*([A-Za-z])[ \t]*[)）][ \t]*|([A-Za-z])(?:[.):][ \t]+|[．、：][ \t]*))([^ \t][\s\S]*)$/;

function splitOptionLabel(text: string): { letter: string; rest: string } | null {
  const m = OPTION_LABEL.exec(text);
  const letter = m?.[1] ?? m?.[2];
  return m && letter && m[3] !== undefined ? { letter: letter.toUpperCase(), rest: m[3] } : null;
}

/** The `index`-th choice without a letter label of its own (「A. Paris」 as the first choice is
 * 「Paris」), so that it is not lettered twice. Only the label of its own position goes. */
export function withoutOptionLabel(text: string, index: number): string {
  const label = splitOptionLabel(text);
  return label && label.letter === String.fromCharCode(65 + (index % 26)) ? label.rest : text;
}

/** The `index`-th choice as printed: 「(A) Paris」. */
export const printedOption = (text: string, index: number) => `${optionLabel(index)} ${withoutOptionLabel(text, index)}`;

/**
 * The answer of a 選擇題 as the teacher version prints it: with the label of the choice it is
 * (「(B) London」), so the key matches the letters on the sheet. Any other answer, and the answer of
 * every other format, prints as it is. The server's `printed_answer`.
 */
export function printedAnswer(format: string | null, answer: string, options: readonly string[]): string {
  if (format !== "選擇題") return answer;
  // A choice of three words or more prints with a full stop its stored answer lacks.
  const plain = (text: string) => text.trim().replace(/\.+$/, "").toLowerCase();
  const bare = plain(splitOptionLabel(answer)?.rest ?? answer);
  for (const [i, o] of options.entries()) {
    const text = withoutOptionLabel(o, i).trim();
    if (text !== "" && plain(text) === bare) return `${optionLabel(i)} ${text}`;
  }
  return answer;
}

export const TRUE_FALSE = ["True", "False"] as const;
/** Empty choices a format starts with when the question has none: the generator writes four
 * options for 選擇題 and at least three for 配對題. */
const STARTING_CHOICES: Record<string, number> = { 選擇題: 4, 配對題: 3 };

const isTrueFalse = (options: readonly string[]) =>
  options.length === 2 &&
  options[0]?.trim().toLowerCase() === "true" &&
  options[1]?.trim().toLowerCase() === "false";
const allBlank = (list: readonly string[]) => list.every((o) => o.trim() === "");

/**
 * The question in another answer format, keeping what still fits and setting aside what does not
 * (never dropping it):
 * - 選擇題／配對題 take the choices the question has; one without any (or with only True／False)
 *   gets back the choices set aside for a 是非題, else empty ones to fill in;
 * - 是非題 prints True／False; other choices are set aside in `kept_options`;
 * - every other format keeps the choices unprinted, ready for a switch back;
 * - 表格整理 needs no data of its own: [`tableOf`] gives the table the prompt names until the
 *   teacher edits it. A table the question has is kept whatever the format;
 * - 圖像組織 gets a T-chart to edit when the question has no organizer yet ([`withOrganizerFor`]);
 *   an organizer the question has is kept whatever the format.
 * The prompt, answer, evidence, hint and versions are never touched.
 */
export function withAnswerFormat(item: WsItem, format: string | null): WsItem {
  const next: WsItem = { ...item, answer_format: format };
  const kept = item.kept_options ?? [];
  if (format === "是非題") {
    if (!isTrueFalse(item.options)) {
      next.options = [...TRUE_FALSE];
      if (!allBlank(item.options)) next.kept_options = item.options;
    }
  } else if (format !== null && format in STARTING_CHOICES) {
    if (allBlank(item.options) || isTrueFalse(item.options)) {
      next.options = kept.length > 0 ? kept : Array.from({ length: STARTING_CHOICES[format] ?? 4 }, () => "");
      if (kept.length > 0) next.kept_options = [];
    }
  }
  return withOrganizerFor(next);
}
