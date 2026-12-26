import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { ObjectiveDraftKind, Unit, WsPictureAsk } from "../../api/types";
import { EXTRAS_LABEL, EXTRAS_OPTIONAL, VOCAB_NAME, onlyWordQuestions, parseWords } from "../../lib/vocab";
import { ExtraChecks } from "../worksheet/WordFields";
import { WordsCard, useWordSuggestions } from "./WordsCard";
import { PatternCard, usePatternSuggestions } from "./PatternCard";
import { RuleCard, usePatternRule } from "./RuleCard";
import { PATTERN_NAME, cleanPattern } from "../../lib/pattern";
import { ruleNote, toSend } from "../../lib/realExamples";
import { useExampleSentences } from "./useExampleSentences";
import { asksValue, cleanAsks } from "../../lib/pictureAsks";
import { ErrorText } from "../common";
import { StepwiseForm } from "../home/StepwiseDialog";
import { pickedUnit } from "../home/UnitPick";
import { ClassReminder, useActiveClasses } from "../prep/ContextChips";
import { BLOOM_PRESETS, compactCounts, countsFor } from "../../lib/bloom";
import { ArticleOptions, AttachDialog, PrivacyReminder, choiceTitle, type AttachWay } from "../material/AttachDialog";
import { useDialogOpener } from "../material/useDialogOpener";
import { materialFields, type MaterialChoice } from "../material/MaterialChooser";
import { MaterialFixButtons, MaterialTextDialog, ParagraphPickerDialog } from "../material/LongMaterial";
import { LibraryPicker, pickedOf } from "../library/LibraryPicker";
import { ExamSectionDialog } from "../library/ExamSections";
import { materialTitle } from "../../lib/materials";
import {
  SECTION_HINT,
  SECTION_PICK,
  SECTION_Q,
  USE_WHOLE_PAPER,
  articleKept,
  articleValue,
  type ExamRange,
} from "../../lib/examSections";
import { type DraftOutcome } from "../objectives/ObjectiveDrafts";
import {
  SAMPLE_ATTACH,
  sampleFields,
  templateSample,
  type Sample,
  type SampleWay,
} from "../template/SampleChooser";
import {
  EXEMPLAR_TEXT,
  HOME_NAME,
  KEEP_AS_TEXT,
  LOOKS_LIKE_WORKSHEET,
  READING_MODES,
  REQUEST_MAX,
  SAMPLE_LINE,
  TAKE_AS_SAMPLE,
  TOOL_CHIP,
  asCreateRequest,
  DEFAULT_COUNT,
  FORMAT_CHOICES,
  kindOf,
  toolOfMode,
  type HomeTool,
  type KindTool,
  type ReadingMode,
  type SheetKind,
  type Tool,
} from "../../lib/create";
import {
  CHANGE_MATERIAL,
  EDIT_TEXT,
  KEPT_LINE,
  PICK_PARAGRAPHS,
  RETRY,
  longMaterialLine,
  rememberOrigin,
  usedParagraphCount,
  type HomeDraft,
} from "../../lib/longMaterial";
import { objectiveOptions, type DraftDecision } from "../../lib/objectives";
import { scrollToEl } from "../../lib/scroll";
import { useAutoGrow } from "../../lib/useAutoGrow";
import {
  ARTICLE_Q_MIMIC,
  ARTICLE_Q_STEPWISE,
  ARTICLE_Q_WORKSHEET,
  COMPOSER_HINT,
  COMPOSER_KEPT_HINT,
  AUTO,
  CLASS_NONE,
  CONFIRM_NOTE,
  CONFIRM_Q,
  COUNT_AUTO_HINT,
  HINT_EDIT_TEXT,
  HINT_KEEP_AS_TEXT,
  HINT_LATER,
  HINT_PICK_PARAGRAPHS,
  HINT_SAMPLE_TEMPLATE,
  HINT_SAMPLE_UPLOAD,
  HINT_TAKE_AS_SAMPLE,
  HINT_USE_ALL,
  LAST_TIME_TAG,
  LATER,
  KIND_Q,
  LESSON_Q,
  SHEET_KINDS,
  MODE_Q,
  MIMIC_PLACEHOLDER,
  QUICK_PLACEHOLDER,
  VOCAB_PLACEHOLDER,
  REQUEST_LABEL,
  ROW_TOOL,
  SAMPLE_Q,
  SETTINGS_LABEL,
  SETTING_LABEL,
  START_GO,
  START_GO_BUSY,
  START_OVER,
  STEP_CONFIRM,
  STEP_DISCOVERY,
  TRY_EXEMPLAR,
  UNIT_NONE,
  USE_ALL,
  countValue as countValueLine,
  currentChoiceLine,
  lastLevel,
  lastMode,
  levelLine,
  levelValue,
  longQuestion,
  rememberLevel,
  rememberMode,
  stepLine,
  type SettingKey,
  type StepKey,
  type StudentLevel,
} from "../../lib/start";
import { NoEdit, StartAnswers, StartCard, StartOption, StartOptions } from "./StartCard";
import { StartDrafts, useStartFlow } from "./useStartFlow";
import { PASTED_KEY, useGuidedDraft } from "./useGuidedDraft";
import { StartSettings, presetTitle } from "./StartSettings";

type StartDialog =
  | { slot: "article"; way: AttachWay }
  | { slot: "sample"; way: SampleWay }
  | { slot: "edit-text"; id: number }
  | { slot: "exam-section"; id: number; title: string }
  | { slot: "pick-paragraphs"; id: number };

/**
 * The questions of one tool, asked inside the home page's chat window (issue #321): one question at a
 * time, in the order the tool needs them. Everything the home composer held (the material, the
 * sample, 只選要用的段落, 題數, the unit) is kept here and sent exactly as it was sent from the home
 * page; only the asking changed.
 */
export function GuidedStart({
  tool,
  units,
  restore,
  fromState,
  onLeave,
  onSwitch,
}: {
  tool: HomeTool;
  units: Unit[] | null;
  /** What the next tool starts from (改 on 要做什麼, or 把它當範本). */
  restore?: HomeDraft | null;
  /** This entry has no saved draft of its own: the router state may fill the window. */
  fromState: boolean;
  /** 改 on 要做什麼: back to the chat's first question. */
  onLeave: (draft: HomeDraft) => void;
  /** 把它當範本: another tool in the same window, with this draft. */
  onSwitch: (tool: HomeTool, draft: HomeDraft) => void;
}) {
  const ids = useId();
  const navigate = useNavigate();
  const {
    text,
    setText,
    choice,
    setChoice,
    sample,
    setSample,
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
    setModeDone,
    setSheetKind,
    words,
    setWords,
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
    setLater,
    setEditing,
    draftNow,
    stepwise,
    designing,
    mimic,
    picked,
    paragraphCount,
    longId,
    steps,
    mainSteps,
    editingStep,
    answered,
    current,
    rowOf,
  } = useGuidedDraft({ tool, restore, fromState });
  /** 自己填 on the 題數 card: what is typed there, kept apart until 好了. */
  const [ownCount, setOwnCount] = useState<string | null>(null);
  /** 好了 was refused because the typed 題數 is out of range. */
  const [countError, setCountError] = useState(false);
  /** The setting whose card is open (改 on 這次的設定); null: the last card itself. */
  const [setting, setSetting] = useState<SettingKey | null>(null);
  /** 年級／程度 (#568), remembered on this browser. */
  const [studentLevel, setStudentLevel] = useState<StudentLevel>(() => lastLevel());
  /** The 題型 card's ticks, kept apart until 好了 (不改了 leaves 題型 as it was). */
  const [formatsDraft, setFormatsDraft] = useState<string[]>([]);
  /** The 需要配圖 card's ticks and words, kept apart until 好了 like 題型. */
  const [picturesDraft, setPicturesDraft] = useState<WsPictureAsk[]>([]);
  /** The words box as it was when 改 opened it, so 不改了 can put it back. */
  const wordsBefore = useRef(words);
  /** The pattern card and the rule as they were when 改 opened them, so 不改了 can put them back. */
  const patternBefore = useRef({ pattern, examples, approach });
  const ruleBefore = useRef(patternRule);
  const picksBefore = useRef(realPicks);
  const classes = useActiveClasses();
  const [dialog, setDialog] = useState<StartDialog | null>(null);
  /** 上次用這個 on the mode card: what this browser chose last time, read once. */
  const [previousMode] = useState<ReadingMode | null>(() => lastMode());
  const boxRef = useRef<HTMLTextAreaElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const ownCountRef = useRef<HTMLInputElement>(null);
  const { openDialog, returnFocus } = useDialogOpener<StartDialog>(setDialog, headingRef);
  useAutoGrow(boxRef, text);

  /** A 單字 or 句型 sheet: its steps replace the reading sheet's mode and settings. */
  const ownSteps = vocabulary || sentencePattern;
  const genTool: Tool | null = stepwise || ownSteps ? null : designing ? toolOfMode(mode) : "mimic";
  const kind: KindTool | "vocabulary" | "pattern" | null = vocabulary
    ? "vocabulary"
    : sentencePattern
      ? "pattern"
      : genTool
        ? kindOf(genTool)
        : null;
  /** The reading sheet's own settings (題數, Bloom, 題型, 需要配圖). */
  const readingSettings = designing && !ownSteps;
  const asksUnit = !stepwise;
  const unitId = asksUnit ? pickedUnit(units, unitPick) : null;
  const material = choice ? materialFields(choice) : null;
  const attachedKey = JSON.stringify([material, mimic && sample ? sampleFields(sample) : null]);
  const flow = useStartFlow(attachedKey);
  const { busy, setBusy, error, setError, ocrBusy, drafts } = flow;
  const typed = text.trim();
  /** What Manna's suggested words are about: the article and the paragraphs used of it. */
  const articleKey = JSON.stringify([material, selection]);
  const suggest = useWordSuggestions(articleKey, setSuggestions);
  const suggestPattern = usePatternSuggestions(articleKey, setPatternSuggestions);
  const askRule = usePatternRule(ruleQuestion, setPatternRule);
  const searchExamples = useExampleSentences(exampleSubject, setExampleSearch);
  const countValue = count.trim() === "" ? null : Number(count);
  /** A class kept from before that is gone (archived, deleted) is not sent, as the row then says. */
  const classId = classPick !== null && (classes === null || classes.some((c) => c.id === classPick)) ? classPick : null;
  /** 年級／程度 goes in front of the request only while no class is chosen (#568). */
  const levelPrefix = classId === null ? levelLine(studentLevel) : "";
  /** The total a Bloom preset is worked out from: the 題數 chosen, else the tool's default. */
  const bloomTotal = countValue ?? DEFAULT_COUNT;
  /** Only the 題型 this tool offers. */
  const pickedFormats = genTool ? FORMAT_CHOICES.filter((f) => formats.includes(f)) : [];
  const draftsOpen = drafts.state !== null;
  /** What the worksheet made now is: it decides which places 需要配圖 offers. */
  const pictureOutput = mode === "after" ? "comprehension" : "worksheet";

  /** 做法 is chosen on the pattern's card; its row follows the answered ones of that sheet. */
  const answeredRows =
    current === null
      ? []
      : steps.slice(0, steps.indexOf(current)).flatMap((step) => {
          const row = answered(step) ? rowOf(step) : null;
          return row ? [row] : [];
        });
  const approachRow = answeredRows.some((r) => r.key === "pattern") ? rowOf("approach") : null;

  // 「要做什麼」 is always the first row while a tool is chosen, also while a later row is edited.
  const rows: Array<{ key: StepKey; label: string; value: string }> = [
    { key: "tool", label: ROW_TOOL, value: HOME_NAME[tool] },
    ...answeredRows,
    ...(approachRow ? [approachRow] : []),
  ];

  function stepLineOf(step: StepKey): string {
    if (step === "sheet" || step === "long") return STEP_DISCOVERY;
    if (step === "confirm") return STEP_CONFIRM;
    return stepLine(mainSteps.indexOf(step) + 1, mainSteps.length);
  }

  /** The attached material changed (another one, or none): what was chosen of the old one goes. */
  function changeChoice(next: MaterialChoice | null) {
    setChoice(next);
    setSelection(null);
    setSelectionLabel(null);
    setLongOk(null);
    setSuggestions(null);
    setPatternSuggestions(null);
  }

  /** Which part of an exam paper is used: the answer to 「要用哪一個大題？」. */
  function chooseRange(id: number, range: ExamRange) {
    setSelection(range?.ids ?? null);
    setSelectionLabel(range?.label ?? null);
    setLongOk(id);
  }

  /** An article was chosen in one of the two dialogs; `range`: with the 大題 already answered. */
  function articleChosen(next: MaterialChoice, range?: ExamRange) {
    changeChoice(next);
    if (range !== undefined && next.picked) chooseRange(next.picked.id, range);
    setError(null);
    setLater(false);
    setDialog(null);
    setEditing(null);
  }

  /** 修改課文: pasted text in its own dialog; a library material (pasted before) in the text editor. */
  function openEdit() {
    if (choice?.way === "paste") openDialog({ slot: "article", way: "paste" });
    else if (picked) openDialog({ slot: "edit-text", id: picked.id });
  }

  /** 只選要用的段落: pasted text is stored in the library first (the paragraphs need ids). */
  async function openPick() {
    if (!choice) return;
    if (choice.way !== "paste") {
      if (picked) openDialog({ slot: "pick-paragraphs", id: picked.id });
      return;
    }
    // The button is disabled while the text is stored, so the opener is read before that.
    const opener = document.activeElement;
    setBusy(true);
    setError(null);
    try {
      const made = await api.createLibraryMaterial({
        kind: "text",
        ...(choice.title.trim() ? { title: choice.title.trim() } : {}),
        text: choice.text,
      });
      setChoice({
        way: "library",
        picked: { id: made.id, title: made.title, paragraph_count: usedParagraphCount(made.paragraphs) },
        title: "",
        text: "",
      });
      // The pasted text has an id now: 全部都用 follows it, so cancelling the picker keeps the answer.
      if (longOk === PASTED_KEY) setLongOk(made.id);
      openDialog({ slot: "pick-paragraphs", id: made.id }, opener);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  /** The text of the attached library material was edited: its paragraphs may be others now. */
  function textEdited(detail: { id: number; title: string; paragraphs: Array<{ id: string; front?: boolean | undefined }> }) {
    setChoice((c) =>
      c?.picked?.id === detail.id
        ? { ...c, picked: { ...c.picked, title: detail.title, paragraph_count: usedParagraphCount(detail.paragraphs) } }
        : c,
    );
    setSuggestions(null);
    setPatternSuggestions(null);
    // The same material, other words in it: the rule is asked about again (what was written stays).
    askRule.drop();
    setPatternRule((r) => (r ? { ...r, key: "" } : r));
    if (selection) {
      const still = selection.filter((id) => detail.paragraphs.some((p) => p.id === id));
      setSelection(still.length > 0 ? still : null);
      if (still.length !== selection.length) setSelectionLabel(null);
    }
    setEditing(null);
    setError(null);
  }

  function chooseSample(next: Sample) {
    setSample(next);
    setDialog(null);
    setEditing(null);
    // The same material cannot be both the sample and the lesson text.
    if (next.kind === "material") setChoice((c) => (c?.picked?.id === next.material.id ? null : c));
  }

  /** 把它當範本: 照我的範本設計 with this material as the sample, in the same window. */
  function takeAsSample() {
    if (!picked) return;
    onSwitch("mimic", {
      ...draftNow(),
      clicked: { tool: "mimic" },
      sample: { kind: "material", material: { id: picked.id, title: picked.title } },
      choice: null,
      selection: null,
      selectionLabel: null,
      longOk: null,
    });
  }

  function keepAsText() {
    if (!picked) return;
    setKeptAsText((kept) => new Set(kept).add(picked.id));
    setEditing(null);
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing || event.keyCode === 229) return;
    // Enter only sends on the last step; anywhere else it does nothing, not even a new line.
    event.preventDefault();
    if (current !== "confirm" || setting !== null) return;
    void send();
  }

  /** The attached material, the paragraphs picked from it and the class. */
  function attachedFields(attached: NonNullable<typeof material>) {
    return {
      ...attached,
      ...(selection && "material_id" in attached ? { paragraph_ids: selection } : {}),
      ...(classId !== null ? { class_id: classId } : {}),
    };
  }

  /** The material fields as the drafts and the word suggestions are asked with. */
  function materialRequest(attached: NonNullable<typeof material>) {
    return {
      ...attachedFields(attached),
      ...(typed || levelPrefix ? { request: [levelPrefix, typed].filter(Boolean).join("\n") } : {}),
    };
  }

  /** Asks for the rule of the pattern as it is now; `replace`: Manna's answer over what was written. */
  function requestRule(replace: boolean) {
    if (!material) return;
    void askRule.ask(
      {
        ...attachedFields(material),
        pattern: cleanPattern(pattern),
        examples: parsedExamples.examples,
        ...(examplePicks.length > 0 ? { real_examples: examplePicks.length } : {}),
      },
      replace,
    );
  }

  // The rule card asks when it opens, once per question: coming back without a change does not.
  useEffect(() => {
    if (current !== "rule" || ruleNow !== null || askRule.waitingFor(ruleQuestion)) return;
    requestRule(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the question stands for what is sent
  }, [current, ruleQuestion, ruleNow === null]);

  async function send() {
    if (busy || kind === null || draftsOpen) return;
    // Nothing to send with: the card that asks for it comes back instead of a message.
    if (mimic && sample === null) {
      setEditing("sample");
      return;
    }
    if (material === null) {
      setEditing("article");
      return;
    }
    // A 單字 or 句型 sheet has one objective, written by the server: nothing to draft.
    if (kind === "vocabulary" || kind === "pattern") {
      await create("", "");
      return;
    }
    // A tool: the chat window has no objective fields, so Manna drafts them first (SIOP G2).
    const none = await flow.askDrafts({ kind: kind as ObjectiveDraftKind, ...materialRequest(material) });
    if (none) await create("", "");
  }

  async function adoptDrafts(outcome: DraftOutcome, decisions: DraftDecision[]) {
    await flow.adopt(decisions);
    await create(outcome.content, outcome.language);
  }

  async function create(content: string, language: string) {
    if (kind === null) return;
    // Only reachable with a confirmed rule.
    const rule = kind === "pattern" ? ruleNow : null;
    if (kind === "pattern" && rule === null) return;
    await flow.submit(async () => {
      const bare = kind === "vocabulary" ? VOCAB_NAME : kind === "pattern" ? PATTERN_NAME : TOOL_CHIP[kind];
      const request = [levelPrefix, typed || bare]
        .filter(Boolean)
        .join("\n");
      const asked = readingSettings ? cleanAsks(pictures, pictureOutput) : [];
      const options = {
        ...objectiveOptions(content, language),
        ...(selection && material && "material_id" in material ? { paragraph_ids: selection } : {}),
        ...(vocabulary ? { words: parseWords(words).words } : {}),
        ...(vocabulary && wordExtras.length > 0 ? { word_extras: wordExtras } : {}),
        ...(examplePicks.length > 0 ? { real_examples: toSend(examplePicks) } : {}),
        ...(rule
          ? {
              pattern: {
                pattern: cleanPattern(pattern),
                examples: parsedExamples.examples,
                form: rule.form.trim(),
                meaning: rule.meaning.trim(),
                function: rule.function.trim(),
                approach,
              },
            }
          : {}),
        ...(readingSettings && countValue !== null ? { question_count: countValue } : {}),
        // A Bloom preset needs a total: the 題數 chosen, else the tool's default (said on its card).
        ...(readingSettings && bloom !== null
          ? { bloom_counts: compactCounts(countsFor(bloom, bloomTotal)), question_count: bloomTotal }
          : {}),
        ...(readingSettings && pickedFormats.length > 0 ? { answer_formats: pickedFormats } : {}),
        ...(asked.length > 0 ? { pictures: asked } : {}),
      };
      const session = await api.createPrepSession(
        asCreateRequest({
          kind,
          request,
          ...(material ?? {}),
          ...(mimic && sample ? sampleFields(sample) : {}),
          ...(Object.keys(options).length > 0 ? { options } : {}),
          ...(classId !== null ? { class_id: classId } : {}),
          ...(unitId !== null ? { unit_id: unitId } : {}),
          entry: "home",
        }),
      );
      // The conversation's 回上一步 comes back to this page, filled in as it is now.
      rememberOrigin(session.id, draftNow());
      navigate(`/prep/${session.id}`);
    });
  }

  // Focus follows what is on screen: the new question is read out and brought into view (never on the
  // first one). The drafts panel focuses its own heading, so it is left alone.
  /** A setting's card stands in for the last card while it is open. */
  const settingOpen = current === "confirm" && setting !== null ? setting : null;
  const atConfirm = current === "confirm" && settingOpen === null;
  const shown: StepKey | SettingKey | "drafts" | null = draftsOpen ? "drafts" : (settingOpen ?? current);
  const seen = useRef<StepKey | SettingKey | "drafts" | null>(null);
  useEffect(() => {
    const previous = seen.current;
    seen.current = shown;
    if (shown === null || shown === "drafts" || previous === null || previous === shown) return;
    const el = headingRef.current;
    if (!el) return;
    el.focus({ preventScroll: true });
    scrollToEl(el, "center");
  }, [shown]);

  // 自己填 opens the box she asked for: the focus goes into it.
  const ownCountOpen = ownCount !== null;
  useEffect(() => {
    if (ownCountOpen) ownCountRef.current?.focus();
  }, [ownCountOpen]);

  const quietRow =
    editingStep !== null && current === editingStep ? (
      <NoEdit onClick={() => setEditing(null)} />
    ) : null;

  /**
   * The composer at the bottom of the chat: what is typed early is kept and sent with 開始產生. The
   * send control is there only on the last step, and 逐步設計 never sends a request.
   */
  const composer = stepwise
    ? null
    : (
        <div className="prep-composer home-chat-composer">
          <label className="sr-only" htmlFor={`${ids}-box`}>
            {REQUEST_LABEL}
          </label>
          <textarea
            id={`${ids}-box`}
            ref={boxRef}
            rows={2}
            maxLength={REQUEST_MAX}
            value={text}
            placeholder={mimic ? MIMIC_PLACEHOLDER : ownSteps ? VOCAB_PLACEHOLDER : QUICK_PLACEHOLDER}
            disabled={busy || draftsOpen}
            aria-describedby={!atConfirm && !draftsOpen ? `${ids}-kept` : undefined}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={onKeyDown}
          />
          <div className="prep-composer-tools">
            {/* While the drafts are open the row holds nothing; it stays for the height. */}
            {draftsOpen ? null : atConfirm ? (
              <>
                <span className="prep-composer-hint" aria-hidden="true">
                  {COMPOSER_HINT}
                </span>
                <button
                  type="button"
                  className="primary-button home-chat-go"
                  disabled={busy}
                  aria-busy={busy || undefined}
                  aria-describedby={ocrBusy ? `${ids}-ocr` : undefined}
                  onClick={() => void send()}
                >
                  {busy ? START_GO_BUSY : START_GO}
                </button>
              </>
            ) : (
              <span className="home-chat-kept" id={`${ids}-kept`}>
                {COMPOSER_KEPT_HINT}
              </span>
            )}
          </div>
        </div>
      );

  function articleCard() {
    const question = stepwise ? ARTICLE_Q_STEPWISE : mimic ? ARTICLE_Q_MIMIC : ARTICLE_Q_WORKSHEET;
    return (
      <StartCard step={stepLineOf("article")} title={question} headingRef={headingRef}>
        {editingStep === "article" && choice && <p className="quiet-note">{currentChoiceLine(choiceTitle(choice))}</p>}
        <StartOptions label={question}>
          <ArticleOptions disabled={busy} onPick={(way) => openDialog({ slot: "article", way })} />
          {stepwise && (
            <StartOption
              title={LATER}
              hint={HINT_LATER}
              disabled={busy}
              onClick={() => {
                changeChoice(null);
                setLater(true);
                setEditing(null);
              }}
            />
          )}
        </StartOptions>
        {designing && (
          <div className="start-quiet">
            <button
              type="button"
              className="text-link is-plain"
              disabled={busy}
              onClick={() => {
                changeChoice({ way: "paste", picked: null, title: "", text: EXEMPLAR_TEXT });
                setEditing(null);
              }}
            >
              {TRY_EXEMPLAR}
            </button>
          </div>
        )}
        {dialog === null && <PrivacyReminder />}
        {quietRow}
      </StartCard>
    );
  }

  function sampleCard() {
    return (
      <StartCard step={stepLineOf("sample")} title={SAMPLE_Q} headingRef={headingRef}>
        {sample === null && choice && (
          <p className="quiet-note">
            {articleKept(articleValue(choiceTitle(choice), selection, selectionLabel, picked?.paragraph_count))}
          </p>
        )}
        <p className="quiet-note">{SAMPLE_LINE}</p>
        <StartOptions label={SAMPLE_Q}>
          {SAMPLE_ATTACH.map(([way, label]) => (
            <StartOption
              key={way}
              title={label}
              hint={way === "upload" ? HINT_SAMPLE_UPLOAD : HINT_SAMPLE_TEMPLATE}
              disabled={busy}
              onClick={() => openDialog({ slot: "sample", way })}
            />
          ))}
        </StartOptions>
        {dialog === null && <PrivacyReminder />}
        {quietRow}
      </StartCard>
    );
  }

  function sheetCard() {
    if (!picked) return null;
    return (
      <StartCard step={stepLineOf("sheet")} title={LOOKS_LIKE_WORKSHEET} headingRef={headingRef}>
        <StartOptions label={LOOKS_LIKE_WORKSHEET}>
          <StartOption title={TAKE_AS_SAMPLE} hint={HINT_TAKE_AS_SAMPLE} disabled={busy} onClick={takeAsSample} />
          <StartOption title={KEEP_AS_TEXT} hint={HINT_KEEP_AS_TEXT} disabled={busy} onClick={keepAsText} />
        </StartOptions>
        {quietRow}
      </StartCard>
    );
  }

  function sectionCard() {
    if (!picked) return null;
    return (
      <StartCard step={stepLineOf("long")} title={SECTION_Q} headingRef={headingRef}>
        <StartOptions label={SECTION_Q}>
          <StartOption
            title={SECTION_PICK}
            hint={SECTION_HINT}
            disabled={busy}
            onClick={() => openDialog({ slot: "exam-section", id: picked.id, title: materialTitle(picked) })}
          />
          <StartOption title={PICK_PARAGRAPHS} hint={HINT_PICK_PARAGRAPHS} disabled={busy} onClick={() => void openPick()} />
          <StartOption
            title={USE_WHOLE_PAPER}
            hint={HINT_USE_ALL}
            disabled={busy}
            onClick={() => {
              chooseRange(picked.id, null);
              setEditing(null);
            }}
          />
        </StartOptions>
        {quietRow}
      </StartCard>
    );
  }

  function longCard() {
    if (paper) return sectionCard();
    if (paragraphCount === null) return null;
    return (
      <StartCard step={stepLineOf("long")} title={longQuestion(paragraphCount)} headingRef={headingRef}>
        <p className="quiet-note">{longMaterialLine(paragraphCount)}</p>
        <StartOptions label={longQuestion(paragraphCount)}>
          <StartOption title={PICK_PARAGRAPHS} hint={HINT_PICK_PARAGRAPHS} disabled={busy} onClick={() => void openPick()} />
          <StartOption title={EDIT_TEXT} hint={HINT_EDIT_TEXT} disabled={busy} onClick={openEdit} />
          <StartOption
            title={USE_ALL}
            hint={HINT_USE_ALL}
            disabled={busy}
            onClick={() => {
              setSelection(null);
              setSelectionLabel(null);
              setLongOk(longId);
              setEditing(null);
            }}
          />
        </StartOptions>
        {quietRow}
      </StartCard>
    );
  }

  function modeCard() {
    return (
      <StartCard step={stepLineOf("mode")} title={MODE_Q} headingRef={headingRef}>
        <StartOptions label={MODE_Q}>
          {READING_MODES.map((m) => (
            <StartOption
              key={m.mode}
              title={m.label}
              hint={m.hint}
              tag={m.mode === previousMode ? LAST_TIME_TAG : undefined}
              disabled={busy}
              onClick={() => {
                setMode(m.mode);
                setModeDone(true);
                rememberMode(m.mode);
                setEditing(null);
              }}
            />
          ))}
        </StartOptions>
        {quietRow}
      </StartCard>
    );
  }

  function kindCard() {
    const choose = (next: SheetKind) => {
      setSheetKind(next);
      setEditing(null);
    };
    return (
      <StartCard step={stepLineOf("kind")} title={KIND_Q} headingRef={headingRef}>
        <StartOptions label={KIND_Q}>
          {SHEET_KINDS.map((k) => (
            <StartOption key={k.kind} title={k.label} hint={k.hint} disabled={busy} onClick={() => choose(k.kind)} />
          ))}
        </StartOptions>
        {quietRow}
      </StartCard>
    );
  }

  /** What the words card and the pattern card show of 「找例句」. */
  const finder = {
    search: exampleSearch,
    loading: searchExamples.loading,
    view: searchExamples.view,
    picks: realPicks,
    onPicks: setRealPicks,
    onSearch: () => {
      if (exampleSubject) {
        void searchExamples.ask(
          "words" in exampleSubject ? { words: [...exampleSubject.words] } : { pattern: exampleSubject.pattern },
        );
      }
    },
  };

  function wordsCard() {
    return (
      <WordsCard
        step={stepLineOf("words")}
        headingRef={headingRef}
        busy={busy}
        words={words}
        setWords={setWords}
        suggestions={suggestions?.key === articleKey ? suggestions : null}
        loading={suggest.loading}
        onSuggest={(count) => {
          if (material) void suggest.ask({ ...materialRequest(material), count });
        }}
        finder={finder}
        onDone={() => {
          setWordsDone(true);
          setEditing(null);
        }}
        quiet={
          editingStep === "words" &&
          notEditing(() => {
            setWords(wordsBefore.current);
            setRealPicks(picksBefore.current);
          })
        }
      />
    );
  }

  const notEditing = (restore: () => void) => (
    <NoEdit
      onClick={() => {
        restore();
        setEditing(null);
      }}
    />
  );

  function patternCard() {
    return (
      <PatternCard
        step={stepLineOf("pattern")}
        headingRef={headingRef}
        busy={busy}
        pattern={pattern}
        setPattern={setPattern}
        examples={examples}
        setExamples={setExamples}
        approach={approach}
        setApproach={setApproach}
        suggestions={patternSuggestions?.key === articleKey ? patternSuggestions : null}
        loading={suggestPattern.loading}
        onSuggest={() => {
          if (material) void suggestPattern.ask(materialRequest(material));
        }}
        finder={finder}
        onDone={() => {
          setPatternDone(true);
          setEditing(null);
        }}
        quiet={
          editingStep === "pattern" &&
          notEditing(() => {
            setPattern(patternBefore.current.pattern);
            setExamples(patternBefore.current.examples);
            setApproach(patternBefore.current.approach);
            setRealPicks(picksBefore.current);
          })
        }
      />
    );
  }

  function ruleCard() {
    return (
      <RuleCard
        step={stepLineOf("rule")}
        headingRef={headingRef}
        busy={busy}
        rule={ruleNow}
        note={ruleNote(ruleNow?.message ?? null, examplePicks.length, parsedExamples.examples.length)}
        loading={askRule.loading}
        onEdit={(rule) => setPatternRule((r) => (r ? { ...r, ...rule, edited: true } : r))}
        onUse={() => {
          setPatternRule((r) => (r ? { ...r, confirmed: true } : r));
          setEditing(null);
        }}
        onAgain={() => {
          setPatternRule((r) => (r ? { ...r, confirmed: false } : r));
          requestRule(true);
        }}
        quiet={
          editingStep === "rule" &&
          notEditing(() => {
            askRule.drop();
            setPatternRule(ruleBefore.current);
          })
        }
      />
    );
  }

  /** The settings this tool takes: 照我的範本設計's 題數, Bloom and 題型 come from its sample. */
  function settingRows(): Array<{ key: SettingKey; label: string; value: string }> {
    const rows: Array<{ key: SettingKey; label: string; value: string }> = [];
    // A teacher without classes or units is not asked about them.
    if (classes && classes.length > 0) {
      const named = classes.find((c) => c.id === classId);
      rows.push({ key: "class", label: SETTING_LABEL.class, value: named ? named.name : CLASS_NONE });
    }
    // #568: without a class, the grade and level the teacher would otherwise type.
    if (classId === null) {
      rows.push({ key: "level", label: SETTING_LABEL.level, value: levelValue(studentLevel) });
    }
    if (readingSettings) {
      rows.push({
        key: "count",
        label: SETTING_LABEL.count,
        value: countValue !== null ? countValueLine(countValue) : `${AUTO}（${COUNT_AUTO_HINT[mode]}）`,
      });
      const preset = BLOOM_PRESETS.find((p) => p.id === bloom);
      rows.push({ key: "bloom", label: SETTING_LABEL.bloom, value: preset ? presetTitle(preset.label) : AUTO });
      rows.push({ key: "formats", label: SETTING_LABEL.formats, value: pickedFormats.length > 0 ? pickedFormats.join("、") : AUTO });
      rows.push({ key: "pictures", label: SETTING_LABEL.pictures, value: asksValue(pictures, pictureOutput) });
    }
    if (units && units.length > 0) {
      const named = units.find((u) => u.id === unitId);
      rows.push({ key: "unit", label: SETTING_LABEL.unit, value: named ? named.title : UNIT_NONE });
    }
    return rows;
  }

  /** 改 on a row of 這次的設定: its card takes the place of the last one. */
  function editSetting(key: SettingKey) {
    setSetting(key);
    setOwnCount(null);
    setCountError(false);
    setFormatsDraft(formats);
    setPicturesDraft(pictures);
  }

  /** An answer on a setting's card: back to the last card, whose heading takes the focus. */
  function settled() {
    setSetting(null);
    setOwnCount(null);
    setCountError(false);
  }

  function confirmCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={CONFIRM_Q} headingRef={headingRef}>
        <p className="quiet-note">{CONFIRM_NOTE}</p>
        <div className="start-confirm">
          <StartAnswers<SettingKey>
            rows={settingRows()}
            label={SETTINGS_LABEL}
            className="start-answers start-settings"
            disabled={busy}
            onEdit={editSetting}
          />
          <ClassReminder classes={classes} classId={classId} disabled={busy} onPick={() => editSetting("class")} />
          {vocabulary && (
            <section className="start-extras">
              <h3>{EXTRAS_LABEL}</h3>
              <p className="quiet-note">{EXTRAS_OPTIONAL}</p>
              <ExtraChecks
                value={wordExtras}
                unrelated={selection !== null && onlyWordQuestions(selectionLabel)}
                disabled={busy}
                onChange={setWordExtras}
              />
            </section>
          )}
          {ocrBusy && (
            <div className="start-go">
              <p role="alert" id={`${ids}-ocr`}>
                {ocrBusy}
              </p>
            </div>
          )}
        </div>
        {quietRow}
      </StartCard>
    );
  }

  /** The quiet way out of a setting's card: nothing changes. */
  const settingQuiet = <NoEdit onClick={settled} />;

  function lessonCard() {
    return (
      <StartCard step={stepLineOf("lesson")} title={LESSON_Q} headingRef={headingRef}>
        <StepwiseForm choice={choice} paragraphIds={selection} section={selectionLabel} onCancel={() => onLeave(draftNow())} cancelLabel={START_OVER} />
        {quietRow}
      </StartCard>
    );
  }

  const card =
    draftsOpen && current === "confirm" ? (
      <StartDrafts
        flow={flow}
        onUse={(outcome, decisions) => void adoptDrafts(outcome, decisions)}
        onSkip={() => void create("", "")}
      />
    ) : current === "article" ? (
      articleCard()
    ) : current === "sample" ? (
      sampleCard()
    ) : current === "sheet" ? (
      sheetCard()
    ) : current === "long" ? (
      longCard()
    ) : current === "kind" ? (
      kindCard()
    ) : current === "words" ? (
      wordsCard()
    ) : current === "pattern" ? (
      patternCard()
    ) : current === "rule" ? (
      ruleCard()
    ) : current === "mode" ? (
      modeCard()
    ) : settingOpen !== null ? (
      <StartSettings
        setting={settingOpen}
        ids={ids}
        headingRef={headingRef}
        busy={busy}
        settingQuiet={settingQuiet}
        settled={settled}
        classes={classes}
        setClassPick={setClassPick}
        studentLevel={studentLevel}
        setStudentLevel={(s: StudentLevel) => {
          setStudentLevel(s);
          rememberLevel(s);
        }}
        mode={mode}
        count={count}
        setCount={setCount}
        ownCount={ownCount}
        setOwnCount={setOwnCount}
        ownCountRef={ownCountRef}
        countError={countError}
        setCountError={setCountError}
        bloomTotal={bloomTotal}
        countValue={countValue}
        setBloom={setBloom}
        genTool={genTool}
        formatsDraft={formatsDraft}
        setFormatsDraft={setFormatsDraft}
        setFormats={setFormats}
        pictureOutput={pictureOutput}
        picturesDraft={picturesDraft}
        setPicturesDraft={setPicturesDraft}
        setPictures={setPictures}
        units={units}
        setUnitPick={setUnitPick}
      />
    ) : current === "confirm" ? (
      confirmCard()
    ) : current === "lesson" ? (
      lessonCard()
    ) : null;

  return (
    <>
      <StartAnswers
        rows={rows}
        disabled={busy || draftsOpen}
        onEdit={(key) => {
          if (key === "tool") onLeave(draftNow());
          else {
            if (key === "words") wordsBefore.current = words;
            picksBefore.current = realPicks;
            if (key === "pattern" || key === "approach") patternBefore.current = { pattern, examples, approach };
            if (key === "rule") ruleBefore.current = patternRule;
            setEditing(key === "approach" ? "pattern" : key);
          }
        }}
      />
      {card}
      <ErrorText message={error} />
      {error && choice && current === "confirm" && (
        <div className="material-fix-note">
          <p className="quiet-note">{KEPT_LINE}</p>
          <MaterialFixButtons
            disabled={busy}
            onEdit={openEdit}
            onChange={() => openDialog({ slot: "article", way: "library" })}
            onRetry={() => void send()}
            retryLabel={RETRY}
          />
        </div>
      )}
      {composer}

      {dialog?.slot === "article" && dialog.way === "library" && (
        <LibraryPicker
          kind="material"
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onPickMaterial={(card, range) =>
            articleChosen({ way: "library", picked: pickedOf(card), title: "", text: "" }, range)
          }
        />
      )}
      {dialog?.slot === "article" && dialog.way !== "library" && (
        <AttachDialog
          way={dialog.way}
          pasted={choice?.way === "paste" ? { title: choice.title, text: choice.text } : undefined}
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onChoice={articleChosen}
        />
      )}
      {dialog?.slot === "edit-text" && (
        <MaterialTextDialog
          materialId={dialog.id}
          from="home"
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onSaved={textEdited}
          otherWay={{ label: CHANGE_MATERIAL, onClick: () => openDialog({ slot: "article", way: "library" }) }}
        />
      )}
      {dialog?.slot === "pick-paragraphs" && (
        <ParagraphPickerDialog
          materialId={dialog.id}
          initial={selection}
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onSave={(chosen) => {
            setSelection(chosen);
            // Saved as it was, the 大題 is still what is used.
            if (JSON.stringify(chosen) !== JSON.stringify(selection)) setSelectionLabel(null);
            // Keeping exactly the default paragraphs is an answer too, the same as 全部都用.
            if (chosen === null) setLongOk(dialog.id);
            setEditing(null);
          }}
        />
      )}
      {dialog?.slot === "exam-section" && (
        <ExamSectionDialog
          materialId={dialog.id}
          title={dialog.title}
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onChoose={(range) => {
            chooseRange(dialog.id, range);
            setDialog(null);
            setEditing(null);
          }}
        />
      )}
      {dialog?.slot === "sample" && dialog.way === "upload" && (
        <AttachDialog
          way="upload"
          purpose="worksheet_sample"
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            if (next.picked) chooseSample({ kind: "material", material: next.picked });
          }}
        />
      )}
      {dialog?.slot === "sample" && dialog.way === "template" && (
        <LibraryPicker
          kind="template"
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onPickTemplate={(card) => chooseSample(templateSample(card))}
        />
      )}
    </>
  );
}
