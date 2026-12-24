import { useCallback, useEffect, useState } from "react";
import { useLocation } from "react-router";
import { api } from "../../api/client";
import type { WsPatternApproach, WsPictureAsk, WsWordExtra } from "../../api/types";
import { choiceTitle } from "../material/AttachDialog";
import type { MaterialChoice } from "../material/MaterialChooser";
import { sampleName, type Sample } from "../template/SampleChooser";
import type { FixedPresetId } from "../../lib/bloom";
import { READING_MODES, type HomeTool, type ReadingMode, type SheetKind } from "../../lib/create";
import { parseWords, wordsValue } from "../../lib/vocab";
import { SECTION_ROW, rangeValue } from "../../lib/examSections";
import { livePicks, pickedCount, type ExampleSearch, type ExampleSubject, type PickedExample } from "../../lib/realExamples";
import {
  APPROACH_LABEL,
  approachLabel,
  cleanPattern,
  parseExamples,
  patternError,
  ruleError,
  ruleKey,
} from "../../lib/pattern";
import { materialFields } from "../material/MaterialChooser";
import {
  isLongMaterial,
  loadHomeDraft,
  saveHomeDraft,
  selectedLine,
  type HomeDraft,
  type HomeRestore,
  type PatternRuleDraft,
  type PatternSuggestions,
  type WordSuggestions,
} from "../../lib/longMaterial";
import {
  LATER,
  ROW_ARTICLE,
  ROW_ARTICLE_MIMIC,
  ROW_KIND,
  ROW_LONG,
  ROW_MODE,
  ROW_PATTERN,
  ROW_RULE,
  RULE_CONFIRMED,
  ROW_SAMPLE,
  ROW_SHEET,
  ROW_WORDS,
  SHEET_KINDS,
  SHEET_KEPT,
  USE_ALL,
  lastMode,
  startToolOf,
  type StepKey,
} from "../../lib/start";
import { useLoad } from "../../lib/useLoad";

/** The id the long-material step is remembered under for pasted text (it has no id yet). */
export const PASTED_KEY = -1;

/**
 * The guided start's draft (#396): what the teacher has answered, restored from the history entry
 * (or the router state) and saved back to it on every change, the paragraph count of pasted text,
 * and what follows from them: the steps that apply, the one asked now and each answered row. Only
 * the draft and `tool` go in; dialogs, focus and the cards stay in `GuidedStart`.
 */
export function useGuidedDraft({
  tool,
  restore,
  fromState,
}: {
  tool: HomeTool;
  restore?: HomeDraft | null;
  fromState: boolean;
}) {
  const location = useLocation();
  // The entry's own saved draft first: it is newer than the state that opened the entry. Only a draft
  // of this tool counts, and the router state fills the window only when the entry has no saved draft.
  const [initial] = useState<HomeDraft | null>(() => {
    const saved = loadHomeDraft(location.key);
    if (saved?.clicked?.tool === tool) return saved;
    if (restore) return restore;
    if (!fromState) return null;
    const state = (location.state as HomeRestore | null)?.restore ?? null;
    return state && startToolOf(state) === tool ? state : null;
  });
  const [text, setText] = useState(initial?.text ?? "");
  const [choice, setChoice] = useState<MaterialChoice | null>(initial?.choice ?? null);
  /** 照我的範本設計's sample; sent only with it. */
  const [sample, setSample] = useState<Sample | null>(initial?.sample ?? null);
  /** Materials the teacher said to keep as the article (no worksheet step for them). */
  const [keptAsText, setKeptAsText] = useState<ReadonlySet<number>>(() => new Set(initial?.keptAsText ?? []));
  /** 只選要用的段落: the ids used of the attached library material (null: all of it). */
  const [selection, setSelection] = useState<string[] | null>(initial?.selection ?? null);
  /** 大題: the exam section `selection` came from (null: none, or picked by paragraph). */
  const [selectionLabel, setSelectionLabel] = useState<string | null>(initial?.selectionLabel ?? null);
  /** The long-material step was answered with 全部都用 for this material (its id; pasted: -1). */
  const [longOk, setLongOk] = useState<number | null>(initial?.longOk ?? null);
  /** 「這是哪個單元的？」, as picked. */
  const [unitPick, setUnitPick] = useState<number | null>(initial?.unitId ?? null);
  /** 學生什麼時候做？ and 題數 as typed ("": Manna decides). */
  const [mode, setMode] = useState<ReadingMode>(initial?.mode ?? lastMode() ?? "during");
  const [count, setCount] = useState(initial?.count ?? "");
  /** 這次要做哪一種？ (null: not answered yet). */
  const [sheetKind, setSheetKind] = useState<SheetKind | null>(
    // A draft from before 種類 was asked had already answered 學生什麼時候做: a reading worksheet.
    initial?.sheetKind ?? (initial?.modeDone ? "reading" : null),
  );
  /** 單字學習單: the words box, whether it was answered, 加選活動 and Manna's suggestions. */
  const [words, setWords] = useState(initial?.words ?? "");
  const [wordsDone, setWordsDone] = useState(initial?.wordsDone ?? false);
  const [wordExtras, setWordExtras] = useState<WsWordExtra[]>(initial?.wordExtras ?? []);
  const [suggestions, setSuggestions] = useState<WordSuggestions | null>(initial?.suggestions ?? null);
  /** 句型學習單: the pattern and textbook sentences, 做法, the suggestions and the rule. */
  const [pattern, setPattern] = useState(initial?.pattern ?? "");
  const [examples, setExamples] = useState(initial?.examples ?? "");
  const [approach, setApproach] = useState<WsPatternApproach>(initial?.approach ?? "discover");
  const [patternDone, setPatternDone] = useState(initial?.patternDone ?? false);
  const [patternSuggestions, setPatternSuggestions] = useState<PatternSuggestions | null>(
    initial?.patternSuggestions ?? null,
  );
  const [patternRule, setPatternRule] = useState<PatternRuleDraft | null>(initial?.patternRule ?? null);
  /** 例句: every tick (see `livePicks`) and the last search's answer. */
  const [realPicks, setRealPicks] = useState<PickedExample[]>(initial?.realPicks ?? []);
  const [exampleSearch, setExampleSearch] = useState<ExampleSearch | null>(initial?.exampleSearch ?? null);
  /** 這次的設定 (#328): 班級 (null: 不指定), a Bloom preset (null: 自動) and 題型 (empty: 自動). */
  const [classPick, setClassPick] = useState<number | null>(initial?.classId ?? null);
  const [bloom, setBloom] = useState<FixedPresetId | null>(initial?.bloom ?? null);
  const [formats, setFormats] = useState<string[]>(initial?.formats ?? []);
  /** 需要配圖 (empty: Manna decides). Asks for places the other 學生什麼時候做 has not are kept, not sent. */
  const [pictures, setPictures] = useState<WsPictureAsk[]>(initial?.pictures ?? []);
  /** 學生什麼時候做？ was answered on this page. */
  const [modeDone, setModeDone] = useState(initial?.modeDone ?? false);
  /** 我想逐步設計: the article is put in later (之後再放). */
  const [later, setLater] = useState(initial?.later ?? false);
  /** The answered row whose card is open again (「改」). */
  const [editing, setEditing] = useState<StepKey | null>(null);

  const draftNow = useCallback(
    (): HomeDraft => ({
      text,
      choice,
      sample,
      clicked: { tool },
      keptAsText: [...keptAsText],
      selection,
      selectionLabel,
      longOk,
      unitId: unitPick,
      mode,
      count,
      modeDone,
      later,
      classId: classPick,
      bloom,
      formats,
      pictures,
      sheetKind: sheetKind ?? undefined,
      words,
      wordsDone,
      wordExtras,
      suggestions,
      pattern,
      examples,
      approach,
      patternDone,
      patternSuggestions,
      patternRule,
      realPicks,
      exampleSearch,
    }),
    [text, choice, sample, tool, keptAsText, selection, selectionLabel, longOk, unitPick, mode, count, modeDone, later, classPick, bloom, formats, pictures, sheetKind, words, wordsDone, wordExtras, suggestions, pattern, examples, approach, patternDone, patternSuggestions, patternRule, realPicks, exampleSearch],
  );
  // Kept per history entry: Back finds the page as it was, even after it was left for a session.
  useEffect(() => {
    saveHomeDraft(location.key, draftNow());
  }, [location.key, draftNow]);

  const pastedText = choice?.way === "paste" ? choice.text : null;
  // How many paragraphs pasted text would become (asked of the server, which owns the rule).
  // The step is a convenience: without a count nothing is asked.
  const pasteCount = useLoad(
    () => api.splitPreview(pastedText ?? "").then((res) => res.paragraph_count),
    pastedText,
    { enabled: pastedText !== null && pastedText.trim() !== "", optional: true },
  ).data;

  const stepwise = tool === "stepwise";
  const designing = tool === "worksheet";
  const mimic = tool === "mimic";
  const picked = choice?.picked ?? null;
  const paragraphCount = choice?.way === "paste" ? pasteCount : (picked?.paragraph_count ?? null);
  const longId = choice?.way === "paste" ? PASTED_KEY : (picked?.id ?? null);
  /** An exam paper asks which 大題 whatever its length, and is never taken for a worksheet (#676). */
  const paper = picked?.exam_paper === true;
  // 逐步設計 asks it too; another long article only says how much is used when that was already chosen.
  const longApplies =
    paper || (longId !== null && (stepwise ? selection !== null : isLongMaterial(paragraphCount)));
  const sheetApplies = designing && picked?.looks_like_worksheet === true && !paper;
  const vocabulary = designing && sheetKind === "vocabulary";
  const parsedWords = parseWords(words);
  const sentencePattern = designing && sheetKind === "pattern";
  const parsedExamples = parseExamples(examples);
  /** What 「找例句」 is about now, and the ticks that count for it. */
  const exampleSubject: ExampleSubject | null = vocabulary
    ? { words: parsedWords.words }
    : sentencePattern
      ? { pattern: cleanPattern(pattern) }
      : null;
  const examplePicks = exampleSubject ? livePicks(realPicks, exampleSubject) : [];
  /** An answered row, with how many sentences were ticked. */
  const withPicks = (value: string) =>
    examplePicks.length > 0 ? `${value}（${pickedCount(examplePicks.length)}）` : value;
  /** What the rule is asked about now. */
  const ruleQuestion = ruleKey(choice ? materialFields(choice) : null, selection, pattern, parsedExamples.examples);
  const ruleNow = patternRule?.key === ruleQuestion ? patternRule : null;
  /** The questions after 種類: what to teach, or when the students do the reading sheet. */
  const lastQuestions: StepKey[] = vocabulary ? ["words"] : sentencePattern ? ["pattern", "rule"] : ["mode"];

  // The steps that apply now, in the order they are asked.
  const steps: StepKey[] = [];
  if (stepwise) {
    steps.push("article");
    if (longApplies) steps.push("long");
    steps.push("lesson");
  } else if (mimic) {
    steps.push("sample", "article");
    if (longApplies) steps.push("long");
    steps.push("confirm");
  } else {
    steps.push("article");
    if (sheetApplies) steps.push("sheet");
    if (longApplies) steps.push("long");
    if (designing) steps.push("kind");
    steps.push(...lastQuestions, "confirm");
  }
  /** The numbered questions: 這份檔案 and 段落 are what Manna found, 最後確認 is the last card. */
  const mainSteps: StepKey[] = stepwise ? ["article", "lesson"] : mimic ? ["sample", "article"] : ["article", "kind", ...lastQuestions];

  // A step that no longer applies (the material it was about is gone) is left: the page moves on.
  /** The step reopened with 改, while it still applies (a step whose material is gone is simply left). */
  const editingStep = editing !== null && steps.includes(editing) ? editing : null;

  function answered(step: StepKey): boolean {
    switch (step) {
      case "sample":
        return sample !== null;
      case "article":
        return choice !== null || (stepwise && later);
      case "sheet":
        return picked !== null && keptAsText.has(picked.id);
      case "long":
        return selection !== null || longOk === longId;
      case "kind":
        return sheetKind !== null;
      case "mode":
        return modeDone;
      case "words":
        return wordsDone && parsedWords.error === null && parsedWords.words.length > 0;
      case "pattern":
        return patternDone && patternError(pattern) === null && parsedExamples.error === null;
      case "rule":
        return ruleNow !== null && ruleNow.confirmed && ruleError(ruleNow) === null;
      default:
        return false;
    }
  }

  const current = editingStep ?? (steps.find((s) => !answered(s)) ?? null);

  function rowOf(step: StepKey): { key: StepKey; label: string; value: string } | null {
    switch (step) {
      case "sample":
        return sample ? { key: step, label: ROW_SAMPLE, value: sampleName(sample) } : null;
      case "article": {
        const label = mimic ? ROW_ARTICLE_MIMIC : ROW_ARTICLE;
        if (!choice) return stepwise && later ? { key: step, label, value: LATER } : null;
        const title = choiceTitle(choice);
        return { key: step, label, value: paragraphCount === null ? title : `${title}（${paragraphCount} 段）` };
      }
      case "sheet":
        return { key: step, label: ROW_SHEET, value: SHEET_KEPT };
      case "long":
        if (paper) {
          return { key: step, label: SECTION_ROW, value: rangeValue(selection, selectionLabel, paragraphCount) };
        }
        return {
          key: step,
          label: ROW_LONG,
          value:
            selection && picked && typeof picked.paragraph_count === "number"
              ? selectedLine(selection.length, picked.paragraph_count)
              : USE_ALL,
        };
      case "kind": {
        const value = SHEET_KINDS.find((k) => k.kind === sheetKind)?.label;
        return value ? { key: step, label: ROW_KIND, value } : null;
      }
      case "words":
        return { key: step, label: ROW_WORDS, value: withPicks(wordsValue(parsedWords.words)) };
      case "pattern":
        return { key: step, label: ROW_PATTERN, value: withPicks(cleanPattern(pattern)) };
      case "rule":
        return { key: step, label: ROW_RULE, value: RULE_CONFIRMED };
      case "approach":
        return { key: step, label: APPROACH_LABEL, value: approachLabel(approach) };
      case "mode":
        return { key: step, label: ROW_MODE, value: READING_MODES.find((m) => m.mode === mode)?.label ?? mode };
      default:
        return null;
    }
  }

  return {
    text,
    setText,
    choice,
    setChoice,
    sample,
    setSample,
    keptAsText,
    setKeptAsText,
    selection,
    setSelection,
    selectionLabel,
    setSelectionLabel,
    paper,
    longOk,
    setLongOk,
    unitPick,
    setUnitPick,
    mode,
    setMode,
    count,
    setCount,
    classPick,
    setClassPick,
    bloom,
    setBloom,
    formats,
    setFormats,
    pictures,
    setPictures,
    modeDone,
    setModeDone,
    sheetKind,
    setSheetKind,
    words,
    setWords,
    wordsDone,
    setWordsDone,
    wordExtras,
    setWordExtras,
    suggestions,
    setSuggestions,
    vocabulary,
    sentencePattern,
    pattern,
    setPattern,
    examples,
    setExamples,
    approach,
    setApproach,
    setPatternDone,
    patternSuggestions,
    setPatternSuggestions,
    patternRule,
    setPatternRule,
    parsedExamples,
    ruleQuestion,
    ruleNow,
    realPicks,
    setRealPicks,
    exampleSearch,
    setExampleSearch,
    exampleSubject,
    examplePicks,
    later,
    setLater,
    editing,
    setEditing,
    draftNow,
    stepwise,
    designing,
    mimic,
    picked,
    paragraphCount,
    longId,
    longApplies,
    sheetApplies,
    steps,
    mainSteps,
    editingStep,
    answered,
    current,
    rowOf,
  };
}
