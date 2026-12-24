import { DRAFT_PREFIX, ORIGIN_PREFIX, readJson, writeJson } from "./storage";
// 長課文與「回上一步」: the words and small rules shared by the home page, the conversation page
// and the worksheet page when a material is long or generation fails because of it.
import type { MaterialChoice, PrepSession, Sample, PatternSuggestion, WordSuggestion, WsPatternApproach, WsPictureAsk, WsWordExtra } from "../api/types";
import { readAsks } from "./pictureAsks";
import { TIERED_NAME, TOOL_CHIP, type HomeTool, type ReadingMode, type SheetKind, type Tool } from "./create";
import { VOCAB_NAME, orderedExtras } from "./vocab";
import { cleanPattern, PATTERN_NAME, fullAsk, ruleKey } from "./pattern";
import { picksFromSession, readPicks, type ExamSearch, type PickedExample } from "./realExamples";
import type { FixedPresetId } from "./bloom";
import type { ChatTool } from "./start";

/** A material with more paragraphs than this is longer than one lesson: the notice shows. */
export const LONG_MATERIAL_PARAGRAPHS = 40;

export const isLongMaterial = (paragraphs: number | null | undefined): boolean =>
  typeof paragraphs === "number" && paragraphs > LONG_MATERIAL_PARAGRAPHS;

export const longMaterialLine = (paragraphs: number): string =>
  `這份課文有 ${paragraphs} 段，比一般一節課長；產生會比較久，後面的段落也比較可能寫得簡略。`;

// ---------------------------------------------------------------- 只選要用的段落

/** The fields of a paragraph that the picker looks at. */
export interface PickableParagraph {
  id: string;
  /** 題組 key such as "6-10"; absent for ordinary materials. */
  group?: string | undefined;
  /** Cover text of an exam paper (not used unless the teacher ticks it). */
  front?: boolean | undefined;
}

/** The paragraphs a material uses when nothing was chosen: all but the front ones (all, if all are front). */
export function defaultParagraphs<T extends PickableParagraph>(paragraphs: readonly T[]): T[] {
  const body = paragraphs.filter((p) => !p.front);
  return body.length > 0 ? body : [...paragraphs];
}

/** How many paragraphs an unselected material uses (what a `null` selection means). */
export const usedParagraphCount = (paragraphs: readonly PickableParagraph[]): number =>
  defaultParagraphs(paragraphs).length;

/** The ticked ids the picker opens with: the saved ones, or else the default selection. */
export function initialSelection(
  paragraphs: readonly PickableParagraph[],
  initial: readonly string[] | null | undefined,
): Set<string> {
  return new Set(initial && initial.length > 0 ? initial : defaultParagraphs(paragraphs).map((p) => p.id));
}

/** What to save for a choice: `null` when it is exactly the default, else the ids in material order. */
export function selectionToSave(paragraphs: readonly PickableParagraph[], chosen: ReadonlySet<string>): string[] | null {
  const def = defaultParagraphs(paragraphs);
  const same = def.length === chosen.size && def.every((p) => chosen.has(p.id));
  return same ? null : paragraphs.filter((p) => chosen.has(p.id)).map((p) => p.id);
}

/** Sets every paragraph between two (inclusive, in material order, either direction) to `on`. */
export function toggleRange(
  paragraphs: readonly PickableParagraph[],
  chosen: ReadonlySet<string>,
  fromId: string,
  toId: string,
  on: boolean,
): Set<string> {
  const a = paragraphs.findIndex((p) => p.id === fromId);
  const b = paragraphs.findIndex((p) => p.id === toId);
  if (a < 0 || b < 0) return new Set(chosen);
  const next = new Set(chosen);
  for (const p of paragraphs.slice(Math.min(a, b), Math.max(a, b) + 1)) {
    if (on) next.add(p.id);
    else next.delete(p.id);
  }
  return next;
}

/** Ticks or unticks a set of paragraphs (a 題組 or the front section). */
export function toggleMany(chosen: ReadonlySet<string>, ids: readonly string[], on: boolean): Set<string> {
  const next = new Set(chosen);
  for (const id of ids) {
    if (on) next.add(id);
    else next.delete(id);
  }
  return next;
}

/** How much of a set of paragraphs is chosen. */
export function tickState(ids: readonly string[], chosen: ReadonlySet<string>): "all" | "some" | "none" {
  const n = ids.filter((id) => chosen.has(id)).length;
  return n === 0 ? "none" : n === ids.length ? "all" : "some";
}

/** Consecutive paragraphs in the picker: the front section, a 題組, or one plain paragraph. */
export type ParagraphRun<T extends PickableParagraph> =
  | { kind: "front"; key: string; items: T[] }
  | { kind: "group"; key: string; group: string; items: T[] }
  | { kind: "plain"; key: string; items: [T] };

export function paragraphRuns<T extends PickableParagraph>(paragraphs: readonly T[]): ParagraphRun<T>[] {
  const runs: ParagraphRun<T>[] = [];
  for (const p of paragraphs) {
    const last = runs[runs.length - 1];
    if (p.front) {
      if (last?.kind === "front") last.items.push(p);
      else runs.push({ kind: "front", key: `front-${p.id}`, items: [p] });
    } else if (p.group) {
      if (last?.kind === "group" && last.group === p.group) last.items.push(p);
      else runs.push({ kind: "group", key: `group-${p.id}`, group: p.group, items: [p] });
    } else {
      runs.push({ kind: "plain", key: `plain-${p.id}`, items: [p] });
    }
  }
  return runs;
}

/** 「第 6–10 題題組（7 段）」 for the key "6-10". */
export function groupLabel(group: string, count: number): string {
  const m = /^\s*(\d+)\s*[-–—~至]\s*(\d+)\s*$/.exec(group);
  const name = m ? `第 ${m[1]}–${m[2]} 題題組` : `第 ${group.trim()} 題題組`;
  return `${name}（${count} 段）`;
}

export const frontLabel = (count: number): string => `封面與作答說明（${count} 段，預設不使用）`;

export const EDIT_TEXT = "修改課文";
export const PICK_PARAGRAPHS = "只選要用的段落";
export const GENERATE_ANYWAY = "照樣產生";
export const BACK_STEP = "回上一步";
export const REGENERATE = "重新產生";
export const RETRY = "再試一次";
export const CHANGE_MATERIAL = "換一份教材";
export const KEPT_LINE = "你輸入的課文和要求都還在。";

/** 「只用其中 12 段（共 52 段）」 */
export const selectedLine = (selected: number, total: number): string => `只用其中 ${selected} 段（共 ${total} 段）`;

// ---------------------------------------------------------------- the home page's draft

/** Everything the home page's chat window holds: kept so that Back, or 回上一步, finds it all again. */
export interface HomeDraft {
  text: string;
  choice: MaterialChoice | null;
  sample: Sample | null;
  /** The tile the teacher chose (`null` inside: the tile was cleared); absent: typed words choose. */
  clicked: { tool: Tool | HomeTool | null } | null;
  /** Materials the teacher said to keep as the article (ids). */
  keptAsText: number[];
  /** 只選要用的段落 (ids of the attached library material); `null`: all of it. */
  selection: string[] | null;
  /** 大題: the label of the exam paper's section `selection` came from (absent: picked by paragraph). */
  selectionLabel?: string | null;
  /** The teacher saw the long-material notice and said 照樣產生 (the material's id). */
  longOk: number | null;
  /** 「這是哪個單元的？」; `null`: none picked. */
  unitId: number | null;
  /** 「Manna 幫我設計」's 學生什麼時候做？ (absent in drafts kept before it existed: 邊讀邊做). */
  mode?: ReadingMode;
  /** 「Manna 幫我設計」's 題數 as typed ("": Manna decides). */
  count?: string;
  /** 「Manna 幫我設計」: 學生什麼時候做？ was answered in the chat window. */
  modeDone?: boolean;
  /** 「我想逐步設計」: the article is put in later (之後再放). */
  later?: boolean;
  /** 這次的設定 (#328): 班級 (`null`: 不指定), a Bloom preset (`null`: 自動) and 題型 (empty: 自動). */
  classId?: number | null;
  bloom?: FixedPresetId | null;
  formats?: string[];
  /** 這次的設定 → 需要配圖 (empty or absent: Manna decides). */
  pictures?: WsPictureAsk[];
  /** 「這次要做哪一種？」 (absent: not answered yet). */
  sheetKind?: SheetKind;
  /** 單字學習單: the words box as typed, and whether 好了 was pressed on it. */
  words?: string;
  wordsDone?: boolean;
  wordExtras?: WsWordExtra[];
  /** What 「請 Manna 從文章挑」 last answered, and the article it read. */
  suggestions?: WordSuggestions | null;
  /** 句型學習單: the pattern and textbook sentences as typed, 做法, and whether 好了 was pressed. */
  pattern?: string;
  examples?: string;
  approach?: WsPatternApproach;
  patternDone?: boolean;
  patternSuggestions?: PatternSuggestions | null;
  /** The rule as Manna wrote it and the teacher changed it. */
  patternRule?: PatternRuleDraft | null;
  /** 歷屆試題例句: the ticked sentences and what the last search answered (both sheet kinds). */
  realPicks?: PickedExample[];
  examSearch?: ExamSearch | null;
}

export interface WordSuggestions {
  /** The attached article and its chosen paragraphs, as asked. */
  key: string;
  words: WordSuggestion[];
  /** What Manna says when there is nothing to tick (or it failed). */
  message: string | null;
  failed: boolean;
}

export interface PatternSuggestions {
  /** The attached article and its chosen paragraphs, as asked. */
  key: string;
  patterns: PatternSuggestion[];
  message: string | null;
  failed: boolean;
}

export interface PatternRuleDraft {
  /** The question it answers (`ruleKey`). */
  key: string;
  /** The pattern asked about, cleaned. */
  pattern: string;
  form: string;
  meaning: string;
  function: string;
  /** The teacher changed a field: a new answer about the same pattern does not replace them. */
  edited: boolean;
  /** 「就用這個」 was pressed. */
  confirmed: boolean;
  sentences: string[];
  message: string | null;
  failed: boolean;
}

export const emptyHomeDraft = (): HomeDraft => ({
  text: "",
  choice: null,
  sample: null,
  clicked: null,
  keptAsText: [],
  selection: null,
  longOk: null,
  unitId: null,
});

/** The article and what was chosen of it: what goes from one tool to the next. */
export const carriedArticle = (draft: HomeDraft | null) => ({
  choice: draft?.choice ?? null,
  selection: draft?.selection ?? null,
  selectionLabel: draft?.selectionLabel ?? null,
  longOk: draft?.longOk ?? null,
});

/** A stored value is taken only when it looks like a draft (anything else reads as no draft). */
function asDraft(value: unknown): HomeDraft | null {
  if (!value || typeof value !== "object") return null;
  const v = value as Partial<HomeDraft>;
  if (typeof v.text !== "string") return null;
  return {
    ...emptyHomeDraft(),
    ...v,
    keptAsText: Array.isArray(v.keptAsText) ? v.keptAsText : [],
    unitId: typeof v.unitId === "number" ? v.unitId : null,
    mode: v.mode === "after" ? "after" : "during",
    count: typeof v.count === "string" ? v.count : "",
    modeDone: v.modeDone === true,
    later: v.later === true,
    pictures: readAsks(v.pictures),
    // A draft kept before 種類 was asked had already answered 學生什麼時候做: it was a reading worksheet.
    sheetKind:
      v.sheetKind === "vocabulary" || v.sheetKind === "pattern" || v.sheetKind === "reading"
        ? v.sheetKind
        : v.modeDone === true
          ? "reading"
          : undefined,
    words: typeof v.words === "string" ? v.words : "",
    wordsDone: v.wordsDone === true,
    wordExtras: Array.isArray(v.wordExtras) ? orderedExtras(v.wordExtras) : [],
    suggestions: v.suggestions && Array.isArray(v.suggestions.words) ? v.suggestions : null,
    pattern: typeof v.pattern === "string" ? v.pattern : "",
    examples: typeof v.examples === "string" ? v.examples : "",
    approach: v.approach === "rule_first" ? "rule_first" : "discover",
    patternDone: v.patternDone === true,
    patternSuggestions:
      v.patternSuggestions && Array.isArray(v.patternSuggestions.patterns) ? v.patternSuggestions : null,
    patternRule: v.patternRule && typeof v.patternRule.form === "string" ? v.patternRule : null,
    realPicks: readPicks(v.realPicks),
    examSearch: v.examSearch && Array.isArray(v.examSearch.groups) ? v.examSearch : null,
  };
}

/** The draft of one history entry (`location.key`): Back to the home page finds it again. */
export const saveHomeDraft = (locationKey: string, draft: HomeDraft) => writeJson(DRAFT_PREFIX + locationKey, draft, "session");
export const loadHomeDraft = (locationKey: string): HomeDraft | null => asDraft(readJson(DRAFT_PREFIX + locationKey, "session"));

/**
 * A fresh history entry (no state yet) gets a key of its own before the router is created.
 * react-router would call every such entry `default`, and the drafts are kept per `location.key`:
 * a new visit would reopen the conversation an older first entry of the tab left. A reload and Back
 * have their state already and keep their key.
 */
export function keyFreshEntry(): void {
  if (window.history.state !== null) return;
  try {
    window.history.replaceState({ key: Math.random().toString(36).slice(2, 10) }, "");
  } catch {
    // The entry stays `default`, as react-router names it.
  }
}

/** What the home page held when it made this session: 回上一步 on the conversation page restores it. */
export const rememberOrigin = (sessionId: number, draft: HomeDraft) => writeJson(ORIGIN_PREFIX + sessionId, draft, "session");
export const loadOrigin = (sessionId: number): HomeDraft | null => asDraft(readJson(ORIGIN_PREFIX + sessionId, "session"));

/**
 * The home page's chat window as far as a conversation still tells it, for 回上一步 when the page's
 * own draft is gone (another browser, cleared storage): the first request, the material (its
 * long-material notice already answered), and — from the first turn's kind — 學生什麼時候做, so
 * nothing is asked again.
 */
export function draftFromSession(s: PrepSession): HomeDraft {
  const first = s.turns[0]?.request ?? "";
  const kind = s.turns[0]?.kind;
  const labels: string[] = [...Object.values(TOOL_CHIP), TIERED_NAME, VOCAB_NAME, PATTERN_NAME];
  const selected = s.options?.paragraph_ids;
  return {
    ...emptyHomeDraft(),
    text: labels.includes(first) ? "" : first,
    choice: s.material
      ? {
          way: "library",
          picked: {
            id: s.material.id,
            title: s.material.title,
            ...(s.material_exam ? { exam_paper: true as const } : {}),
            ...(typeof s.material_paragraphs === "number" ? { paragraph_count: s.material_paragraphs } : {}),
          },
          title: "",
          text: "",
        }
      : null,
    selection: selected && selected.length > 0 ? selected : null,
    selectionLabel: s.material_exam?.section ?? null,
    pictures: readAsks(s.options?.pictures),
    // The session was made with this material, so its long-material notice is already answered.
    longOk: s.material ? s.material.id : null,
    // 邊讀邊做／讀完再做 is told by the first turn's kind; any other kind leaves it unanswered.
    ...(kind === "comprehension"
      ? { sheetKind: "reading" as const, mode: "after" as const, modeDone: true }
      : kind === "worksheet"
        ? { sheetKind: "reading" as const, mode: "during" as const, modeDone: true }
        : kind === "vocabulary"
          ? {
              realPicks: picksFromSession(s),
              sheetKind: "vocabulary" as const,
              words: (s.options?.words ?? []).join("\n"),
              wordsDone: (s.options?.words ?? []).length > 0,
              wordExtras: orderedExtras(s.options?.word_extras ?? []),
            }
          : kind === "pattern"
            ? patternFromSession(s)
            : {}),
  };
}

/** What a conversation that made a 句型學習單 tells of its steps. */
function patternFromSession(s: PrepSession): Partial<HomeDraft> {
  const asked = s.options?.pattern;
  if (!asked) return { sheetKind: "pattern" };
  const ask = fullAsk(asked);
  const selected = s.options?.paragraph_ids;
  const selection = selected && selected.length > 0 ? selected : null;
  return {
    sheetKind: "pattern",
    realPicks: picksFromSession(s, cleanPattern(ask.pattern)),
    pattern: ask.pattern,
    examples: ask.examples.join("\n"),
    approach: ask.approach,
    patternDone: true,
    patternRule: s.material
      ? {
          key: ruleKey({ material_id: s.material.id }, selection, ask.pattern, ask.examples),
          pattern: ask.pattern,
          form: ask.form,
          meaning: ask.meaning,
          function: ask.function,
          edited: true,
          confirmed: true,
          sentences: [],
          message: null,
          failed: false,
        }
      : null,
  };
}

/**
 * 「用同一篇做…」: 「Manna 幫我設計」 with this conversation's library article and the kind of worksheet
 * already answered.
 */
export function sameArticleDraft(
  s: PrepSession,
  material: NonNullable<PrepSession["material"]>,
  sheetKind: SheetKind,
): HomeDraft {
  const selected = s.options?.paragraph_ids;
  return {
    ...emptyHomeDraft(),
    clicked: { tool: "worksheet" },
    choice: {
      way: "library",
      picked: {
        id: material.id,
        title: material.title,
        ...(s.material_exam ? { exam_paper: true as const } : {}),
        ...(typeof s.material_paragraphs === "number" ? { paragraph_count: s.material_paragraphs } : {}),
      },
      title: "",
      text: "",
    },
    selection: selected && selected.length > 0 ? selected : null,
    selectionLabel: s.material_exam?.section ?? null,
    longOk: material.id,
    sheetKind,
  };
}

/**
 * Router state of the home page (/): `restore` starts the chat from this draft (回上一步; its
 * `clicked.tool`, read with `startToolOf`, says which tool), `startTool` starts this tool empty.
 */
export interface HomeRestore {
  restore?: HomeDraft;
  startTool?: ChatTool;
}
