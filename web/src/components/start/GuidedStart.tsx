import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { ObjectiveDraftKind, Unit } from "../../api/types";
import type { CreateCarry } from "../../pages/CreatePage";
import { ErrorText } from "../common";
import { StepwiseForm } from "../home/StepwiseDialog";
import { UnitPick, pickedUnit } from "../home/UnitPick";
import { ARTICLE_WAYS, AttachDialog, PrivacyReminder, choiceTitle, type AttachWay } from "../material/AttachDialog";
import { materialFields, type MaterialChoice } from "../material/MaterialChooser";
import { MaterialFixButtons, MaterialTextDialog, ParagraphPickerDialog } from "../material/LongMaterial";
import { LibraryPicker, pickedOf } from "../library/LibraryPicker";
import { type DraftOutcome } from "../objectives/ObjectiveDrafts";
import {
  SAMPLE_ATTACH,
  sampleFields,
  sampleName,
  templateSample,
  type Sample,
  type SampleWay,
} from "../template/SampleChooser";
import {
  COUNT_HINT,
  COUNT_MAX,
  COUNT_MIN,
  COUNT_RANGE_ERROR,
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
  kindOf,
  toolOfMode,
  type HomeTool,
  type KindTool,
  type ReadingMode,
  type Tool,
} from "../../lib/create";
import {
  CHANGE_MATERIAL,
  EDIT_TEXT,
  KEPT_LINE,
  PICK_PARAGRAPHS,
  RETRY,
  isLongMaterial,
  loadHomeDraft,
  longMaterialLine,
  rememberOrigin,
  saveHomeDraft,
  selectedLine,
  usedParagraphCount,
  type HomeDraft,
  type HomeRestore,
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
  CONFIRM_NOTE,
  CONFIRM_Q,
  COUNT_LABEL,
  COUNT_PLACEHOLDER,
  HINT_ARTICLE_LIBRARY,
  HINT_ARTICLE_PASTE,
  HINT_ARTICLE_UPLOAD,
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
  LESSON_Q,
  MODE_Q,
  MIMIC_PLACEHOLDER,
  MORE_SETTINGS,
  NO_EDIT,
  QUICK_PLACEHOLDER,
  REQUEST_LABEL,
  ROW_ARTICLE,
  ROW_ARTICLE_MIMIC,
  ROW_LONG,
  ROW_MODE,
  ROW_SAMPLE,
  ROW_SHEET,
  ROW_TOOL,
  SAMPLE_Q,
  SHEET_KEPT,
  START_GO,
  START_OVER,
  STEP_CONFIRM,
  STEP_DISCOVERY,
  TRY_EXEMPLAR,
  USE_ALL,
  currentChoiceLine,
  lastMode,
  longQuestion,
  rememberMode,
  startToolOf,
  stepLine,
  type StepKey,
} from "../../lib/start";
import { StartAnswers, StartCard, StartOption, StartOptions } from "./StartCard";
import { StartDrafts, useStartFlow } from "./useStartFlow";

type StartDialog =
  | { slot: "article"; way: AttachWay }
  | { slot: "sample"; way: SampleWay }
  | { slot: "edit-text"; id: number }
  | { slot: "pick-paragraphs"; id: number };

/** The id the long-material step is remembered under for pasted text (it has no id yet). */
const PASTED_KEY = -1;

const ARTICLE_HINT: Record<AttachWay, string> = {
  upload: HINT_ARTICLE_UPLOAD,
  library: HINT_ARTICLE_LIBRARY,
  paste: HINT_ARTICLE_PASTE,
};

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
  /** The long-material step was answered with 全部都用 for this material (its id; pasted: -1). */
  const [longOk, setLongOk] = useState<number | null>(initial?.longOk ?? null);
  /** 「這是哪個單元的？」, as picked. */
  const [unitPick, setUnitPick] = useState<number | null>(initial?.unitId ?? null);
  /** 學生什麼時候做？ and 題數 as typed ("": Manna decides). */
  const [mode, setMode] = useState<ReadingMode>(initial?.mode ?? lastMode() ?? "during");
  const [count, setCount] = useState(initial?.count ?? "");
  /** 開始產生 was refused because 題數 is out of range. */
  const [countError, setCountError] = useState(false);
  /** How many paragraphs pasted text would become (asked of the server, which owns the rule). */
  const [counted, setCounted] = useState<{ text: string; count: number } | null>(null);
  const [dialog, setDialog] = useState<StartDialog | null>(null);
  /** 學生什麼時候做？ was answered on this page. */
  const [modeDone, setModeDone] = useState(initial?.modeDone ?? false);
  /** 我想逐步設計: the article is put in later (之後再放). */
  const [later, setLater] = useState(initial?.later ?? false);
  /** The answered row whose card is open again (「改」). */
  const [editing, setEditing] = useState<StepKey | null>(null);
  /** 上次用這個 on the mode card: what this browser chose last time, read once. */
  const [previousMode] = useState<ReadingMode | null>(() => lastMode());
  const boxRef = useRef<HTMLTextAreaElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  /** What had the focus when a dialog opened: it gets it back when the dialog closes without a choice. */
  const openerRef = useRef<HTMLElement | null>(null);
  useAutoGrow(boxRef, text);

  const draftNow = useCallback(
    (): HomeDraft => ({
      text,
      choice,
      sample,
      clicked: { tool },
      keptAsText: [...keptAsText],
      selection,
      longOk,
      unitId: unitPick,
      mode,
      count,
      modeDone,
      later,
    }),
    [text, choice, sample, tool, keptAsText, selection, longOk, unitPick, mode, count, modeDone, later],
  );
  // Kept per history entry: Back finds the page as it was, even after it was left for a session.
  useEffect(() => {
    saveHomeDraft(location.key, draftNow());
  }, [location.key, draftNow]);

  const pastedText = choice?.way === "paste" ? choice.text : null;
  useEffect(() => {
    if (pastedText === null || !pastedText.trim()) return undefined;
    let alive = true;
    api
      .splitPreview(pastedText)
      .then((res) => alive && setCounted({ text: pastedText, count: res.paragraph_count }))
      // The step is a convenience: without a count nothing is asked.
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [pastedText]);
  const pasteCount = pastedText !== null && counted?.text === pastedText ? counted.count : null;

  const stepwise = tool === "stepwise";
  const designing = tool === "worksheet";
  const mimic = tool === "mimic";
  const genTool: Tool | null = stepwise ? null : designing ? toolOfMode(mode) : "mimic";
  const kind: KindTool | null = genTool ? kindOf(genTool) : null;
  const asksUnit = !stepwise;
  const unitId = asksUnit ? pickedUnit(units, unitPick) : null;
  const material = choice ? materialFields(choice) : null;
  const attachedKey = JSON.stringify([material, mimic && sample ? sampleFields(sample) : null]);
  const flow = useStartFlow(attachedKey);
  const { busy, setBusy, error, setError, ocrBusy, drafts } = flow;
  const typed = text.trim();
  const countValue = count.trim() === "" ? null : Number(count);
  const countOk =
    countValue === null || (Number.isInteger(countValue) && countValue >= COUNT_MIN && countValue <= COUNT_MAX);
  const picked = choice?.picked ?? null;
  const paragraphCount = choice?.way === "paste" ? pasteCount : (picked?.paragraph_count ?? null);
  const longId = choice?.way === "paste" ? PASTED_KEY : (picked?.id ?? null);
  const longApplies = !stepwise && isLongMaterial(paragraphCount) && longId !== null;
  const sheetApplies = designing && picked?.looks_like_worksheet === true;
  const draftsOpen = drafts.state !== null;

  // The steps that apply now, in the order they are asked.
  const steps: StepKey[] = [];
  if (stepwise) steps.push("article", "lesson");
  else if (mimic) {
    steps.push("sample", "article");
    if (longApplies) steps.push("long");
    steps.push("confirm");
  } else {
    steps.push("article");
    if (sheetApplies) steps.push("sheet");
    if (longApplies) steps.push("long");
    steps.push("mode", "confirm");
  }
  /** The numbered questions: 這份檔案 and 段落 are what Manna found, 最後確認 is the last card. */
  const mainSteps: StepKey[] = stepwise ? ["article", "lesson"] : mimic ? ["sample", "article"] : ["article", "mode"];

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
      case "mode":
        return modeDone;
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
        return {
          key: step,
          label: ROW_LONG,
          value:
            selection && picked && typeof picked.paragraph_count === "number"
              ? selectedLine(selection.length, picked.paragraph_count)
              : USE_ALL,
        };
      case "mode":
        return { key: step, label: ROW_MODE, value: READING_MODES.find((m) => m.mode === mode)?.label ?? mode };
      default:
        return null;
    }
  }

  // 「要做什麼」 is always the first row while a tool is chosen, also while a later row is edited.
  const rows: Array<{ key: StepKey; label: string; value: string }> = [
    { key: "tool", label: ROW_TOOL, value: HOME_NAME[tool] },
    ...(current === null
      ? []
      : steps.slice(0, steps.indexOf(current)).flatMap((step) => {
          const row = answered(step) ? rowOf(step) : null;
          return row ? [row] : [];
        })),
  ];

  function stepLineOf(step: StepKey): string {
    if (step === "sheet" || step === "long") return STEP_DISCOVERY;
    if (step === "confirm") return STEP_CONFIRM;
    return stepLine(mainSteps.indexOf(step) + 1, mainSteps.length);
  }

  /** A dialog opens: what had the focus is remembered, so closing it without choosing gives it back. */
  function openDialog(next: StartDialog, opener: Element | null = document.activeElement) {
    // Safari and Firefox on macOS leave the focus on the body after a click: only a real control is
    // remembered, so anything else falls back to the card's heading.
    const control = opener instanceof HTMLElement && opener !== document.body && !opener.matches(":disabled");
    openerRef.current = control ? opener : null;
    setDialog(next);
  }

  /** The attached material changed (another one, or none): what was chosen of the old one goes. */
  function changeChoice(next: MaterialChoice | null) {
    setChoice(next);
    setSelection(null);
    setLongOk(null);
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
    setSelection((now) => {
      if (!now) return now;
      const still = now.filter((id) => detail.paragraphs.some((p) => p.id === id));
      return still.length > 0 ? still : null;
    });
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
    if (current !== "confirm") return;
    void send();
  }

  async function send() {
    if (busy || kind === null || draftsOpen) return;
    if (designing && !countOk) {
      setCountError(true);
      return;
    }
    // Nothing to send with: the card that asks for it comes back instead of a message.
    if (mimic && sample === null) {
      setEditing("sample");
      return;
    }
    if (material === null) {
      setEditing("article");
      return;
    }
    // A tool: the chat window has no objective fields, so Manna drafts them first (SIOP G2).
    const none = await flow.askDrafts({
      kind: kind as ObjectiveDraftKind,
      ...material,
      ...(selection && "material_id" in material ? { paragraph_ids: selection } : {}),
      ...(typed ? { request: typed } : {}),
    });
    if (none) await create("", "");
  }

  async function adoptDrafts(outcome: DraftOutcome, decisions: DraftDecision[]) {
    await flow.adopt(decisions);
    await create(outcome.content, outcome.language);
  }

  async function create(content: string, language: string) {
    if (kind === null) return;
    await flow.submit(async () => {
      const request = typed || TOOL_CHIP[kind];
      const options = {
        ...objectiveOptions(content, language),
        ...(selection && material && "material_id" in material ? { paragraph_ids: selection } : {}),
        ...(designing && countValue !== null ? { question_count: countValue } : {}),
      };
      const session = await api.createPrepSession(
        asCreateRequest({
          kind,
          request,
          ...(material ?? {}),
          ...(mimic && sample ? sampleFields(sample) : {}),
          ...(Object.keys(options).length > 0 ? { options } : {}),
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
  const shown: StepKey | "drafts" | null = draftsOpen ? "drafts" : current;
  const seen = useRef<StepKey | "drafts" | null>(null);
  useEffect(() => {
    const previous = seen.current;
    seen.current = shown;
    if (shown === null || shown === "drafts" || previous === null || previous === shown) return;
    const el = headingRef.current;
    if (!el) return;
    el.focus({ preventScroll: true });
    scrollToEl(el, "center");
  }, [shown]);

  const returnFocus = useCallback(() => {
    const opener = openerRef.current;
    if (opener?.isConnected) return opener;
    return headingRef.current;
  }, []);
  /** 更多設定: what is already chosen here goes along, so the form opens filled in. */
  const carry: CreateCarry = { carry: { choice, sample: mimic ? sample : null, unitId: unitPick } };
  const quietRow =
    editingStep !== null && current === editingStep ? (
      <div className="start-quiet">
        <button type="button" className="text-link is-plain" onClick={() => setEditing(null)}>
          {NO_EDIT}
        </button>
      </div>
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
            placeholder={mimic ? MIMIC_PLACEHOLDER : QUICK_PLACEHOLDER}
            disabled={busy || draftsOpen}
            aria-describedby={current !== "confirm" && !draftsOpen ? `${ids}-kept` : undefined}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={onKeyDown}
          />
          <div className="prep-composer-tools">
            {/* While the drafts are open the row holds nothing; it stays for the height. */}
            {draftsOpen ? null : current === "confirm" ? (
              <>
                <span className="prep-composer-hint" aria-hidden="true">
                  {COMPOSER_HINT}
                </span>
                <button
                  type="button"
                  className="primary-button home-chat-go"
                  disabled={busy}
                  aria-describedby={ocrBusy ? `${ids}-ocr` : undefined}
                  onClick={() => void send()}
                >
                  {START_GO}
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
          {ARTICLE_WAYS.map(([way, label]) => (
            <StartOption
              key={way}
              title={label}
              hint={ARTICLE_HINT[way]}
              disabled={busy}
              onClick={() => openDialog({ slot: "article", way })}
            />
          ))}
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

  function longCard() {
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

  function confirmCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={CONFIRM_Q} headingRef={headingRef}>
        <p className="quiet-note">{CONFIRM_NOTE}</p>
        <div className="start-confirm">
          {designing && (
            <div className="start-count">
              <label htmlFor={`${ids}-count`}>{COUNT_LABEL}</label>
              <input
                id={`${ids}-count`}
                type="text"
                inputMode="numeric"
                value={count}
                placeholder={COUNT_PLACEHOLDER}
                disabled={busy}
                aria-describedby={`${ids}-count-hint`}
                aria-invalid={countError && !countOk ? true : undefined}
                onChange={(e) => {
                  setCount(e.target.value.replace(/\D/g, "").slice(0, 2));
                  setCountError(false);
                }}
              />
              <span className="quiet-note" id={`${ids}-count-hint`}>
                {COUNT_HINT[mode]}
              </span>
              <ErrorText message={countError && !countOk ? COUNT_RANGE_ERROR : null} />
            </div>
          )}
          <UnitPick units={units} value={unitId} disabled={busy} onChange={setUnitPick} />
          <div className="start-go">
            {ocrBusy && (
              <p role="alert" id={`${ids}-ocr`}>
                {ocrBusy}
              </p>
            )}
          </div>
          {genTool && (
            <Link className="text-link is-plain" to={`/create/${genTool}`} state={carry}>
              {MORE_SETTINGS}
            </Link>
          )}
        </div>
        {quietRow}
      </StartCard>
    );
  }

  function lessonCard() {
    return (
      <StartCard step={stepLineOf("lesson")} title={LESSON_Q} headingRef={headingRef}>
        <StepwiseForm choice={choice} onCancel={() => onLeave(draftNow())} cancelLabel={START_OVER} />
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
    ) : current === "mode" ? (
      modeCard()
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
          else setEditing(key);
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
          onPickMaterial={(card) => {
            changeChoice({ way: "library", picked: pickedOf(card), title: "", text: "" });
            setError(null);
            setLater(false);
            setDialog(null);
            setEditing(null);
          }}
        />
      )}
      {dialog?.slot === "article" && dialog.way !== "library" && (
        <AttachDialog
          way={dialog.way}
          pasted={choice?.way === "paste" ? { title: choice.title, text: choice.text } : undefined}
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            changeChoice(next);
            setError(null);
            setLater(false);
            setDialog(null);
            setEditing(null);
          }}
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
            // Keeping exactly the default paragraphs is an answer too, the same as 全部都用.
            if (chosen === null) setLongOk(dialog.id);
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
