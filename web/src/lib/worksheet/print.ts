import type {
  WorksheetContent,
  WsAudience,
  WsBlock,
  WsItem,
  WsItemTier,
  WsLevel,
  WsScaffold,
  WsSheet,
  WsSheetBlock,
} from "../../api/types";
import { isDiscover } from "../pattern";
import { BLOCK_KIND_LABEL, LEVELS, LEVEL_LABEL } from "./labels";

/** Writing lines under a 簡答題, the same in every version (`ANSWER_LINES` on the server). */
const LINES = 3;

/**
 * Writing lines under a question, as the server prints them (`answer_lines`): 簡答題 (and a
 * question without a format) the same in every version (issue #289: a version with more support
 * never gets less room to write), 段落寫作 two more. The other formats are answered on the
 * choices, in the blanks, in the table (表格整理) or in the box (圖像組織).
 */
export function answerLines(item: Pick<WsItem, "answer_format">, _level: WsLevel): number {
  if (item.answer_format === null || item.answer_format === "簡答題") return LINES;
  if (item.answer_format === "段落寫作") return LINES + 2;
  return 0;
}

export interface SheetItem {
  item: WsItem;
  /** Continuous through the sheet, from 1. */
  no: number;
  lines: number;
}

export interface SheetBlock {
  block: WsBlock;
  /** "A", "B", … for the warm-up and the activity blocks that print; "" for the exit ticket and
   * for a block that does not print. */
  label: string;
  items: SheetItem[];
  scaffolds: WsScaffold[];
  /** False when the block has nothing to print in this version besides its heading (e.g. a step
   * that did not succeed): the editor still shows it, the printed sheet and exports leave it out. */
  printed: boolean;
}

export interface ProjectedSheet {
  level: WsLevel;
  audience: WsAudience;
  objectives: string[];
  blocks: SheetBlock[];
}

const letter = (index: number) => {
  const initial = String.fromCharCode(65 + (index % 26));
  return index < 26 ? initial : `${initial}${Math.floor(index / 26) + 1}`;
};

/** Whether a block has anything to print in one version besides its heading (the server's rule). */
function printable(block: WsBlock, items: SheetItem[], scaffolds: WsScaffold[], audience: WsAudience): boolean {
  return (
    items.length > 0 ||
    scaffolds.some((s) =>
      s.type === "procedural" ? s.steps.some((step) => step.trim() !== "") : s.content.trim() !== "",
    ) ||
    block.vocabulary.some((v) => v.word.trim() !== "") ||
    block.instructions.trim() !== "" ||
    (audience === "teacher" && block.teacher_notes.trim() !== "")
  );
}

/**
 * What one version prints, the way the server assembles it: enabled blocks in order, the items
 * and scaffolds of that version, letters for the warm-up and activity blocks that print and one
 * running item number. Blocks with nothing to print stay in the list (the editor shows them) with
 * `printed: false` and no letter. `audience` is carried along; whether answers are drawn is the
 * view's decision (the student view never renders them).
 */
export function projectSheet(content: WorksheetContent, level: WsLevel, audience: WsAudience): ProjectedSheet {
  let no = 0;
  let lettered = 0;
  const discover = isDiscover(content);
  const blocks: SheetBlock[] = [];
  for (const block of content.blocks) {
    if (!block.enabled) continue;
    const shown = block.items.filter((item) => item.levels.includes(level));
    // Older Bloom worksheets can assign a whole block to a different version.
    if (block.bloom != null && block.items.length > 0 && shown.length === 0) continue;
    const items = shown.map((item) => ({ item, no: ++no, lines: answerLines(item, level) }));
    // Steps Manna put on an exit ticket do not print (mirrors `assemble::exit_ticket_default_steps`).
    const scaffolds = block.scaffolds.filter(
      (s) =>
        s.levels.includes(level) && !(block.kind === "exit_ticket" && s.type === "procedural" && s.origin === "ai"),
    );
    const printed = printable(block, items, scaffolds, audience);
    // 自己找規則: the rule prints as a last page of its own, with no letter.
    const lastPage = discover && block.pattern_step === "rule";
    const label = block.kind === "exit_ticket" || lastPage || !printed ? "" : letter(lettered++);
    blocks.push({ block, label, items, scaffolds, printed });
  }
  return {
    level,
    audience,
    // 自己找規則: the teacher version only, so the students do not read the pattern first.
    objectives: (discover ? audience === "teacher" : content.show_objectives)
      ? content.objectives.map((o) => o.student_facing_en.trim()).filter((t) => t !== "")
      : [],
    blocks,
  };
}

/** The version a worksheet opens on: 一般版 when there is one. */
export function firstShownLevel(levels: readonly WsLevel[]): WsLevel {
  return levels.includes("standard") ? "standard" : (levels[0] ?? "standard");
}

/** Whether there is a question to make the other versions from (the server's 409 otherwise). */
export function hasSourceQuestion(content: WorksheetContent): boolean {
  const source = firstShownLevel(content.levels);
  return content.blocks.some((b) => b.enabled && b.items.some((i) => i.levels.includes(source)));
}

/**
 * This version's part of a question when 差異化學習單 wrote it (#632): its own wording, 怎麼開始 and
 * 怎麼分享. Undefined for the 一般版 and for the support of a sheet made the old way, which had a
 * tier for 一般版 too and none of these fields.
 */
export function madeTier(item: WsItem, level: WsLevel): WsItemTier | undefined {
  const tiers = item.tiers ?? [];
  const tier = tiers.find((t) => t.level === level);
  if (!tier || level === "standard") return undefined;
  const own = [tier.prompt, tier.options, tier.start, tier.share].some((v) => v !== undefined);
  return own || !tiers.some((t) => t.level === "standard") ? tier : undefined;
}

/** A version's wording of the choices, used only while it still has as many as the question. */
export function versionOptions(item: WsItem, tier: WsItemTier | undefined): string[] {
  return tier?.options && tier.options.length === item.options.length ? tier.options : item.options;
}

/** The words under one question in one version (mirrors the server's projection). */
export function printedItem(item: WsItem, level: WsLevel) {
  const tier = item.tiers?.find((t) => t.level === level);
  const made = madeTier(item, level) !== undefined;
  return {
    prompt: tier?.prompt?.trim() ? tier.prompt : item.prompt,
    options: versionOptions(item, tier),
    start: (tier?.start ?? []).map((l) => l.trim()).filter((l) => l !== "").join(" "),
    share: tier?.share?.trim() ?? "",
    hint: made ? "" : (item.hint?.trim() ?? ""),
    frame: made ? "" : (item.frame?.trim() ?? ""),
  };
}

/** Whether the teacher version draws an answer (or a scoring note) for this question. */
export function itemHasAnswer(item: WsItem): boolean {
  return (
    item.answer.trim() !== "" ||
    (item.tiers ?? []).some((t) => t.answer.trim() !== "" || t.scoring.trim() !== "") ||
    (item.organizer?.sections.some((s) => s.cells.some((c) => c.answer.trim() !== "")) ?? false)
  );
}

/** Printed above a block's numbered steps (mirrors `assemble::STEPS_LEAD`). */
export const STEPS_LEAD = "Follow the steps below.";

/** A block's own number of a question: the `n` of its id `<block>-i<n>` (mirrors `assemble::own_number`). */
export function ownNumber(itemId: string): number | null {
  const at = itemId.lastIndexOf("-i");
  if (at < 0) return null;
  const n = Number(itemId.slice(at + 2));
  return Number.isInteger(n) && n > 0 && /^\d+$/.test(itemId.slice(at + 2)) ? n : null;
}

/** A block's own question numbers and the numbers one version prints for them. */
export function printedNumbers(items: ReadonlyArray<{ item: { id: string }; no: number }>): Map<number, number> {
  const map = new Map<number, number>();
  for (const { item, no } of items) {
    const own = ownNumber(item.id);
    if (own !== null) map.set(own, no);
  }
  return map;
}

const ITEM_REF =
  /\b(items?|questions?|q)(\s*#?\s*)(\d{1,2}(?:\s*(?:,\s*(?:and\s+|or\s+)?|and|or|&|–|—|-|to)\s*\d{1,2})*)\b/gi;

/**
 * The text as the sheet prints it: 「item 2」 of a block is the question its version numbers 5
 * (mirrors `assemble::renumber_refs`). A number with no question of the block stays.
 */
export function renumberRefs(text: string, printed: ReadonlyMap<number, number>): string {
  if (printed.size === 0 || [...printed].every(([own, no]) => own === no)) return text;
  return text.replace(ITEM_REF, (_m, word: string, gap: string, numbers: string) =>
    `${word}${gap}${numbers.replace(/\d{1,2}/g, (d) => String(printed.get(Number(d)) ?? d))}`,
  );
}

const OWN_NUMBER = /^\s*(?:[(（]\s*[0-9]{1,3}\s*[)）]|[0-9]{1,3}\s*[.)．、）])/;

/**
 * The prompt without a question number of its own at the start (「1. ______」「(2) Why…」「3) …」
 * 「4、…」): the sheet numbers its questions itself (mirrors `assemble::without_own_number`). A
 * number that starts the sentence (「3.5 million …」) or a prompt that is only a number stays.
 */
export function withoutOwnNumber(prompt: string): string {
  const m = OWN_NUMBER.exec(prompt);
  if (!m) return prompt;
  const rest = prompt.slice(m[0].length);
  if (/^[0-9]/.test(rest)) return prompt;
  const trimmed = rest.trimStart();
  return trimmed === "" ? prompt : trimmed;
}

/** The name of a block in the teacher's words, e.g. 「A 暖身」. */
export function blockName(block: WsBlock, label: string): string {
  const kind = BLOCK_KIND_LABEL[block.kind];
  return label ? `${label} ${kind}` : kind;
}

export function moveBlock(blocks: WsBlock[], id: string, toIndex: number): WsBlock[] {
  const from = blocks.findIndex((b) => b.id === id);
  if (from < 0 || toIndex < 0 || toIndex >= blocks.length || from === toIndex) return blocks;
  const next = [...blocks];
  const [moved] = next.splice(from, 1);
  if (!moved) return blocks;
  next.splice(toIndex, 0, moved);
  return next;
}

export const percent = (ratio: number) => `${Math.round(ratio * 1000) / 10}%`;

/**
 * The version a question's hint prints in (mirrors `assemble::hint_shown`): the lowest of the
 * worksheet's versions, where support is greatest (基礎版 when there is one); 一般版 when none is
 * set. A 閱讀理解題 of one version prints its hints there.
 */
export function hintLevel(levels: readonly WsLevel[]): WsLevel {
  return LEVELS.find((l) => levels.includes(l)) ?? "standard";
}

/** The label over a question's hint: where it prints, or why it does not. */
export function hintLabel(levels: readonly WsLevel[], itemLevels: readonly WsLevel[]): string {
  const where = LEVEL_LABEL[hintLevel(levels)];
  if (!itemLevels.includes(hintLevel(levels))) return `提示（只印在${where}；這題不在${where}，不會印出）`;
  return levels.length > 1 ? `提示（只印在${where}）` : "提示";
}

/**
 * Whether `level` prints the questions' own sentence frames (mirrors `assemble::frame_shown`):
 * 基礎版 and 一般版, and 進階版 only when it is the only kind of version.
 */
export function frameShown(level: WsLevel, levels: readonly WsLevel[]): boolean {
  return level !== "advanced" || !levels.some((l) => l !== "advanced");
}

/** How the worksheet names one of its blocks now. */
export interface SheetBlockName {
  /** The letter it prints with; "" when it prints without one (or is switched off). */
  label: string;
  /** 「D 區」, else its title in 「」, else 「第 n 區」: what the prep conversation calls it (`prep/chat/origin.rs`). */
  name: string;
  /** Switched off: the editor does not draw it, so there is nothing to go to. */
  off: boolean;
}

const TITLE_CHARS = 30;

/** Every block of a sheet the server assembled, the rule's own last page (句型學習單) included. */
export const sheetBlocks = (sheet: WsSheet): WsSheetBlock[] =>
  sheet.last_page ? [...sheet.blocks, sheet.last_page] : sheet.blocks;

/**
 * The worksheet's blocks by id, lettered as the editor first shows them (the student version of
 * [`firstShownLevel`]). After the teacher adds, removes or moves blocks these letters no longer match
 * the draft's: `b3` was the draft's C and may now print as D.
 */
export function sheetBlockNames(content: WorksheetContent): ReadonlyMap<string, SheetBlockName> {
  const sheet = projectSheet(content, firstShownLevel(content.levels), "student");
  const labels = new Map(sheet.blocks.map((entry) => [entry.block.id, entry.label]));
  return new Map(content.blocks.map((block, index) => {
    const label = labels.get(block.id) ?? "";
    const title = [...block.title.trim()];
    const name = label
      ? `${label} 區`
      : title.length
        ? `「${title.length > TITLE_CHARS ? `${title.slice(0, TITLE_CHARS).join("")}…` : title.join("")}」`
        : `第 ${index + 1} 區`;
    return [block.id, { label, name, off: !block.enabled }];
  }));
}

/**
 * The English label printed before a hint (mirrors `export::common::hint_label`): empty when the
 * hint already opens with one of its own (「Start with:」, 「Hint:」), so it is not said twice (#597).
 */
export function printedHintLabel(hint: string): string {
  const head = hint.trimStart().toLowerCase();
  if (
    head.startsWith("start with:") ||
    head.startsWith("start with：") ||
    head.startsWith("hint:") ||
    head.startsWith("hint：")
  ) {
    return "";
  }
  return "Hint: ";
}
