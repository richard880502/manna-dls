import { useCallback, useEffect, useId, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import type { CreateCarry } from "../../pages/CreatePage";
import { api, errorMessage } from "../../api/client";
import type { DraftReviewStart, ObjectiveDraftKind, Unit } from "../../api/types";
import { ErrorText } from "../common";
import { Icon } from "../Icon";
import {
  ARTICLE_WAYS,
  AttachDialog,
  AttachMenu,
  MaterialChip,
  PrivacyReminder,
  choiceTitle,
  type AttachWay,
} from "../material/AttachDialog";
import { materialFields, type MaterialChoice, type PickedMaterial } from "../material/MaterialChooser";
import { WorksheetNotice } from "../material/WorksheetNotice";
import {
  LongMaterialNotice,
  MaterialFixButtons,
  MaterialTextDialog,
  ParagraphPickerDialog,
  SelectionLine,
} from "../material/LongMaterial";
import { type DraftOutcome } from "../objectives/ObjectiveDrafts";
import { StartDrafts, useStartFlow } from "../start/useStartFlow";
import { StepwiseDialog } from "./StepwiseDialog";
import { UnitPick, pickedUnit } from "./UnitPick";
import { PrepCards } from "./PrepCards";
import { usePopover } from "../Popover";
import { LibraryPicker, pickedOf } from "../library/LibraryPicker";
import {
  SAMPLE_ATTACH,
  sampleFields,
  sampleName,
  templateSample,
  type Sample,
  type SampleWay,
} from "../template/SampleChooser";
import {
  ATTACH_LESSON_TEXT,
  ATTACH_SAMPLE,
  COUNT_HINT,
  COUNT_MAX,
  COUNT_MIN,
  COUNT_RANGE_ERROR,
  READING_MODES,
  LESSON_TEXT_CHIP_LABEL,
  MATERIAL_REQUIRED,
  QUICK_NEED_LESSON_TEXT,
  QUICK_NEED_SAMPLE,
  REQUEST_MAX,
  SAMPLE_CHIP_LABEL,
  TAKE_AS_SAMPLE,
  STEPWISE_PLACEHOLDER,
  TOOL_CHIP,
  articleTitleFromText,
  asCreateRequest,
  isPastedArticle,
  isStepwise,
  kindOf,
  toolFromWords,
  toolOfMode,
  type HomeTool,
  type ReadingMode,
  type StartKind,
  type StartTool,
  type Tool,
} from "../../lib/create";
import {
  CHANGE_MATERIAL,
  KEPT_LINE,
  RETRY,
  isLongMaterial,
  loadHomeDraft,
  rememberOrigin,
  saveHomeDraft,
  selectedLine,
  usedParagraphCount,
  type HomeDraft,
  type HomeRestore,
} from "../../lib/longMaterial";
import { objectiveOptions, type DraftDecision } from "../../lib/objectives";
import { useAutoGrow } from "../../lib/useAutoGrow";

const QUICK_PLACEHOLDER = "例如：B1 程度，多一點需要推論的題目";
const MIMIC_PLACEHOLDER = "例如：照這份的樣式，題目少一點、加一題寫作";

type QuickDialog =
  | { slot: "article"; way: AttachWay }
  | { slot: "sample"; way: SampleWay }
  | { slot: "stepwise" }
  | { slot: "edit-text"; id: number }
  | { slot: "pick-paragraphs"; id: number };

/** The id the long-material notice's 照樣產生 is remembered under for pasted text (it has no id yet). */
const PASTED_KEY = -1;

/**
 * The home page's way into prepping: the four coloured cards (PrepCards) and, once a card is
 * chosen, the quick box below them: one composer box (text, 附上 controls, send). A card is the only
 * way in (issue #288 took 「或直接跟 Manna 說」 away: it made the same sheets as 「Manna 幫我設計」).
 * 「Manna 幫我設計」 asks 學生什麼時候做？ (邊讀邊做: a 完整學習單; 讀完再做: 閱讀理解題) and takes a
 * 題數, which the server keeps exactly. Typed words pick a tile only in a draft kept from before.
 *
 * 照我的學習單做 (the first tile) gives the card two slots, 附上學習單範本 and 附上課文, and sends a
 * 完整學習單 in the sample's style, as /create/mimic does. A worksheet put in the article slot under
 * another tile offers 把它當範本, which moves it into the 範本 slot here.
 */
export function QuickBox({ units }: { units: Unit[] | null }) {
  const ids = useId();
  const navigate = useNavigate();
  const location = useLocation();
  // Coming back (browser Back, or 回上一步 on the conversation page): the box is as it was left.
  const [initial] = useState<HomeDraft | null>(
    () => (location.state as HomeRestore | null)?.restore ?? loadHomeDraft(location.key),
  );
  /** 「＋新增備課」 sent her here with a tool chosen. */
  const startTool = (location.state as Partial<StartTool> | null)?.startTool ?? null;
  const [text, setText] = useState(initial?.text ?? "");
  const [choice, setChoice] = useState<MaterialChoice | null>(initial?.choice ?? null);
  /** 照我的學習單做's sample; kept while another tile is chosen, but sent only with it. */
  const [sample, setSample] = useState<Sample | null>(initial?.sample ?? null);
  /** null: the teacher has not chosen a tile, so typed words choose. */
  const [clicked, setClicked] = useState<{ tool: Tool | HomeTool | null } | null>(initial?.clicked ?? null);
  /** Materials the teacher said to keep as the article (no worksheet notice for them). */
  const [keptAsText, setKeptAsText] = useState<ReadonlySet<number>>(() => new Set(initial?.keptAsText ?? []));
  /** 只選要用的段落: the ids used of the attached library material (null: all of it). */
  const [selection, setSelection] = useState<string[] | null>(initial?.selection ?? null);
  /** The long-material notice was answered with 照樣產生 for this material (its id; pasted: -1). */
  const [longOk, setLongOk] = useState<number | null>(initial?.longOk ?? null);
  /** 「這是哪個單元的？」, as picked. */
  const [unitPick, setUnitPick] = useState<number | null>(initial?.unitId ?? null);
  /** 「Manna 幫我設計」: 學生什麼時候做？ and 題數 as typed ("": Manna decides). */
  const [mode, setMode] = useState<ReadingMode>(initial?.mode ?? "during");
  const [count, setCount] = useState(initial?.count ?? "");
  /** 送出 was refused because 題數 is out of range. */
  const [countError, setCountError] = useState(false);
  /** How many paragraphs pasted text would become (asked of the server, which owns the rule). */
  const [counted, setCounted] = useState<{ text: string; count: number } | null>(null);
  const [dialog, setDialog] = useState<QuickDialog | null>(null);
  /** 照我的學習單做 was sent without its sample or its lesson text. */
  const [needSlots, setNeedSlots] = useState(false);
  /**
   * An article pasted into the box went to the article slot instead (#319): what was pasted and the
   * article it replaced, so 放回框裡 can undo it. Gone once the attached article changes otherwise.
   */
  const [movedPaste, setMovedPaste] = useState<{ text: string; previous: MaterialChoice | null } | null>(null);
  const articleMenu = usePopover();
  const sampleMenu = usePopover();
  const { triggerRef: articleTrigger } = articleMenu;
  const { triggerRef: sampleTrigger } = sampleMenu;
  const boxRef = useRef<HTMLTextAreaElement>(null);
  /** The composer shows once a card is chosen (or when the box comes back filled in). */
  const [revealed, setRevealed] = useState(
    () => startTool !== null || Boolean(initial && (initial.clicked || initial.text.trim() || initial.choice || initial.sample)),
  );
  /** Bumped when a card reveals the box: focus goes into it. */
  const [focusTick, setFocusTick] = useState(0);
  useAutoGrow(boxRef, text);

  const draftNow = useCallback(
    (): HomeDraft => ({
      text,
      choice,
      sample,
      clicked,
      keptAsText: [...keptAsText],
      selection,
      longOk,
      unitId: unitPick,
      mode,
      count,
    }),
    [text, choice, sample, clicked, keptAsText, selection, longOk, unitPick, mode, count],
  );
  // Kept per history entry: Back finds the box as it was, even after the page was left for a session.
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
      // The notice is a convenience: without a count nothing is said.
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [pastedText]);
  const pasteCount = pastedText !== null && counted?.text === pastedText ? counted.count : null;
  const backToArticle = useCallback(() => articleTrigger.current, [articleTrigger]);
  const backToSample = useCallback(() => sampleTrigger.current, [sampleTrigger]);

  const tile: Tool | HomeTool | null = clicked ? clicked.tool : toolFromWords(text);
  /** 我想逐步設計 is the lesson workspace's door, not a generator tool: it has no kind of its own. */
  const stepwise = isStepwise(tile);
  /** 「Manna 幫我設計」 is chosen: 學生什麼時候做？ picks its tool, 題數 goes along. */
  const designing = tile === "worksheet";
  const tool: Tool | null = isStepwise(tile) ? null : designing ? toolOfMode(mode) : tile;
  const countValue = count.trim() === "" ? null : Number(count);
  const countOk = countValue === null || (Number.isInteger(countValue) && countValue >= COUNT_MIN && countValue <= COUNT_MAX);
  const mimic = tool === "mimic";
  /** Asked where worksheets may come of it: 逐步設計 asks for its unit itself, 課堂活動 makes none. */
  const asksUnit = !stepwise && tool !== "activity";
  const unitId = asksUnit ? pickedUnit(units, unitPick) : null;
  const material = choice ? materialFields(choice) : null;
  const attachedKey = JSON.stringify([material, mimic && sample ? sampleFields(sample) : null]);
  // 送出 refused while a material is still being read is said beside the arrow, while the same ones are attached.
  const flow = useStartFlow(attachedKey);
  const { busy, setBusy, error, setError, ocrBusy, needMaterial, setNeedMaterial, drafts } = flow;
  const typed = text.trim();
  // No tile and no tool word: an attached article makes the first tile's 完整學習單; text alone asks
  // Manna (a chat: no article needed).
  const kind: StartKind | null = stepwise ? null : tool ? kindOf(tool) : material ? "worksheet" : typed ? "chat" : null;
  const missing = needMaterial && material === null && kind !== null && kind !== "chat";
  /** 照我的學習單做 waits for a sample, then for the lesson text. */
  const slotsNeeded = !mimic ? null : sample === null ? QUICK_NEED_SAMPLE : material === null ? QUICK_NEED_LESSON_TEXT : null;
  const need = (mimic ? (needSlots ? slotsNeeded : null) : missing ? MATERIAL_REQUIRED : null) ?? ocrBusy;
  const picked = choice?.picked ?? null;
  const paragraphCount = choice?.way === "paste" ? pasteCount : (picked?.paragraph_count ?? null);
  const longId = choice?.way === "paste" ? PASTED_KEY : (picked?.id ?? null);
  const longShown =
    !stepwise && selection === null && isLongMaterial(paragraphCount) && longId !== null && longOk !== longId;
  const worksheetLike =
    !mimic && !stepwise && picked?.looks_like_worksheet === true && !keptAsText.has(picked.id) ? picked : null;

  async function send() {
    // 我想逐步設計: the unit dialog next (the article and what was typed go along: a name, or an
    // article pasted straight into the box); nothing is required.
    if (stepwise) {
      if (!busy) setDialog({ slot: "stepwise" });
      return;
    }
    if (busy || kind === null || drafts.state !== null) return;
    if (designing && !countOk) {
      setCountError(true);
      return;
    }
    if (mimic && slotsNeeded !== null) {
      setNeedSlots(true);
      return;
    }
    if (kind !== "chat" && material === null) {
      setNeedMaterial(true);
      return;
    }
    if (kind === "chat" || material === null) {
      await create("", "");
      return;
    }
    // A tool: the quick box has no objective fields, so Manna drafts them first (SIOP G2).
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
      const request = typed || (kind === "chat" ? "" : TOOL_CHIP[kind]);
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
      // The conversation's 回上一步 comes back to this box, filled in as it is now.
      rememberOrigin(session.id, draftNow());
      navigate(`/prep/${session.id}`);
    });
  }

  /** The attached material changed (another one, or none): what was chosen of the old one goes. */
  function changeChoice(next: MaterialChoice | null) {
    setChoice(next);
    setSelection(null);
    setLongOk(null);
    setMovedPaste(null);
  }

  /**
   * An article pasted into the box is attached instead (#319): the box holds a request or a lesson
   * name, and is cut at REQUEST_MAX. It is titled by its first line or sentence, as 貼上文字 would.
   */
  function pasteIntoBox(event: ClipboardEvent<HTMLTextAreaElement>) {
    const pasted = event.clipboardData.getData("text/plain");
    if (!isPastedArticle(pasted)) return;
    event.preventDefault();
    const previous = choice;
    changeChoice({ way: "paste", picked: null, title: articleTitleFromText(pasted), text: pasted.trim() });
    setMovedPaste({ text: pasted, previous });
    setNeedMaterial(false);
    setError(null);
  }

  /** 放回框裡: the paste goes into the box after all, and the article that was attached comes back. */
  function putPasteBack() {
    if (!movedPaste) return;
    const { text: pasted, previous } = movedPaste;
    changeChoice(previous);
    setText((now) => (now.trim() ? `${now}\n${pasted}` : pasted));
    boxRef.current?.focus();
  }

  /** 修改課文: pasted text in its own dialog; a library material (pasted before) in the text editor. */
  function openEdit() {
    if (choice?.way === "paste") setDialog({ slot: "article", way: "paste" });
    else if (picked) setDialog({ slot: "edit-text", id: picked.id });
  }

  /** 只選要用的段落: pasted text is stored in the library first (the paragraphs need ids). */
  async function openPick() {
    if (!choice) return;
    if (choice.way !== "paste") {
      if (picked) setDialog({ slot: "pick-paragraphs", id: picked.id });
      return;
    }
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
      setDialog({ slot: "pick-paragraphs", id: made.id });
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
    setError(null);
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing || event.keyCode === 229) return;
    event.preventDefault();
    void send();
  }

  const pickTool = useCallback(
    (t: HomeTool, keepFocus = false) => {
      setClicked({ tool: t });
      setNeedMaterial(false);
      setNeedSlots(false);
      setRevealed(true);
      // Arrow keys move through the cards: focus stays on them.
      if (!keepFocus) setFocusTick((n) => n + 1);
    },
    [setNeedMaterial],
  );
  // 「＋新增備課」, also while she is on this very page: each choice there is a new history entry
  // carrying its tool, taken once per entry.
  const [startedFor, setStartedFor] = useState<string | null>(null);
  if (startTool && startedFor !== location.key) {
    setStartedFor(location.key);
    pickTool(startTool);
  }
  useEffect(() => {
    if (focusTick > 0) boxRef.current?.focus();
  }, [focusTick]);
  // The tool was taken: drop it from the history entry, so Back (to this entry) does not choose it again.
  useEffect(() => {
    if (startTool) navigate(`${location.pathname}${location.search}`, { replace: true, state: null });
  }, [startTool, navigate, location.pathname, location.search]);

  /**
   * 更多設定: the full form for the chosen tool. What is already attached here (the article, pasted
   * or picked, and 照我的學習單做's sample) goes along in the history state, so the form opens
   * filled in instead of asking for it again.
   */
  const fullFormPath = tool ? `/create/${tool}` : null;
  // The unit goes as picked: the form decides for itself whether its tool asks.
  const carry: CreateCarry = { carry: { choice, sample: mimic ? sample : null, unitId: unitPick } };

  function chooseSample(next: Sample) {
    setSample(next);
    setDialog(null);
    // The same material cannot be both the sample and the lesson text.
    if (next.kind === "material") setChoice((c) => (c?.picked?.id === next.material.id ? null : c));
  }

  /** 把它當範本: 照我的學習單做 with this material as the sample; the lesson text goes in next. */
  function takeAsSample(m: PickedMaterial) {
    setClicked({ tool: "mimic" });
    setSample({ kind: "material", material: { id: m.id, title: m.title } });
    changeChoice(null);
    setNeedMaterial(false);
    setNeedSlots(false);
    articleTrigger.current?.focus();
  }

  const articleLabel = mimic ? ATTACH_LESSON_TEXT : "附上文章";
  const shownSample = mimic ? sample : null;

  return (
    <>
      <PrepCards
        tile={tile}
        busy={busy}
        onPick={pickTool}
        review={{ article: choice, paragraphIds: selection } satisfies DraftReviewStart}
      />
      {revealed && (
        <>
          <section className="compose-card is-quick" aria-label="快速開始">
            <label className="sr-only" htmlFor={`${ids}-box`}>
              給 Manna 的要求
            </label>
            <textarea
              id={`${ids}-box`}
              ref={boxRef}
              className="prompt-input"
              rows={2}
              maxLength={REQUEST_MAX}
              value={text}
              placeholder={mimic ? MIMIC_PLACEHOLDER : stepwise ? STEPWISE_PLACEHOLDER : QUICK_PLACEHOLDER}
              disabled={busy}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={onKeyDown}
              onPaste={pasteIntoBox}
            />
            {(shownSample || choice) && (
              <div className="prompt-chips">
                {shownSample && (
                  <MaterialChip
                    label={SAMPLE_CHIP_LABEL}
                    title={sampleName(shownSample)}
                    meta={shownSample.kind === "template" ? `${shownSample.template.section_count} 區` : undefined}
                    icon={shownSample.kind === "template" ? "template" : "file"}
                    disabled={busy}
                    onRemove={() => setSample(null)}
                  />
                )}
                {choice && (
                  <MaterialChip
                    label={mimic ? LESSON_TEXT_CHIP_LABEL : undefined}
                    title={choiceTitle(choice)}
                    disabled={busy}
                    onRemove={() => changeChoice(null)}
                  />
                )}
              </div>
            )}
            {movedPaste && (
              <p className="prompt-moved quiet-note" role="status">
                {mimic ? "已把貼上的文字當成課文附上。" : "已把貼上的文字當成文章附上。"}
                <button type="button" className="text-link is-plain" disabled={busy} onClick={putPasteBack}>
                  放回框裡
                </button>
              </p>
            )}
            <div className={`prompt-toolbar${mimic ? " has-two-slots" : ""}`}>
              {mimic && (
                <AttachMenu
                  id={`${ids}-sample`}
                  label={ATTACH_SAMPLE}
                  icon="template"
                  ways={SAMPLE_ATTACH}
                  menu={sampleMenu}
                  disabled={busy}
                  onPick={(way) => setDialog({ slot: "sample", way })}
                />
              )}
              <AttachMenu
                id={`${ids}-attach`}
                label={articleLabel}
                icon="paperclip"
                ways={ARTICLE_WAYS}
                menu={articleMenu}
                disabled={busy}
                onPick={(way) => setDialog({ slot: "article", way })}
              />
              {need && (
                <p className={`prompt-need${mimic || need === ocrBusy ? " is-by-send" : ""}`} id={`${ids}-need`} role="alert">
                  {need}
                </p>
              )}
              <button
                type="button"
                className="send-button"
                aria-label="送出"
                aria-describedby={need ? `${ids}-need` : undefined}
                disabled={busy || (kind === null && !stepwise) || drafts.state !== null}
                onClick={() => void send()}
              >
                <Icon name="send" />
              </button>
            </div>
          </section>

          {designing && (
            <div className="quick-design">
              <fieldset className="quick-design-when" disabled={busy}>
                <legend>學生什麼時候做？</legend>
                {READING_MODES.map((m) => (
                  <label key={m.mode} className={`quick-design-mode${mode === m.mode ? " is-chosen" : ""}`}>
                    <input
                      type="radio"
                      name={`${ids}-mode`}
                      value={m.mode}
                      checked={mode === m.mode}
                      onChange={() => setMode(m.mode)}
                    />
                    <span className="quick-design-mode-name">{m.label}</span>
                    <span className="quick-design-mode-hint">{m.hint}</span>
                  </label>
                ))}
              </fieldset>
              <div className="quick-design-count">
                <label htmlFor={`${ids}-count`}>題數</label>
                <input
                  id={`${ids}-count`}
                  type="text"
                  inputMode="numeric"
                  value={count}
                  placeholder="自動"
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
            </div>
          )}

          {asksUnit && <UnitPick units={units} value={unitId} disabled={busy} onChange={setUnitPick} />}

          {longShown && paragraphCount !== null && (
            <LongMaterialNotice
              paragraphs={paragraphCount}
              disabled={busy}
              onEdit={openEdit}
              onPick={() => void openPick()}
              onGo={() => {
                setLongOk(longId);
                void send();
              }}
            />
          )}
          {selection && picked && typeof picked.paragraph_count === "number" && (
            <SelectionLine disabled={busy} onChange={() => void openPick()}>
              {selectedLine(selection.length, picked.paragraph_count)}
            </SelectionLine>
          )}

          {worksheetLike && (
            <WorksheetNotice
              useLabel={TAKE_AS_SAMPLE}
              disabled={busy}
              onUse={() => takeAsSample(worksheetLike)}
              onKeep={() => setKeptAsText((kept) => new Set(kept).add(worksheetLike.id))}
            />
          )}

          <StartDrafts
            flow={flow}
            onUse={(outcome, decisions) => void adoptDrafts(outcome, decisions)}
            onSkip={() => void create("", "")}
          />

          {fullFormPath && (
            <p className="home-more">
              <Link className="text-link is-plain" to={fullFormPath} state={carry}>
                更多設定（班級、題數、Bloom、題型）
              </Link>
            </p>
          )}
        </>
      )}
      <ErrorText message={error} />
      {error && choice && (
        <div className="material-fix-note">
          <p className="quiet-note">{KEPT_LINE}</p>
          <MaterialFixButtons
            disabled={busy}
            onEdit={openEdit}
            onChange={() => setDialog({ slot: "article", way: "library" })}
            onRetry={() => void send()}
            retryLabel={RETRY}
          />
        </div>
      )}
      {revealed && dialog === null && <PrivacyReminder />}

      {dialog?.slot === "stepwise" && (
        <StepwiseDialog choice={choice} typed={typed} onClose={() => setDialog(null)} />
      )}
      {dialog?.slot === "article" && dialog.way === "library" && (
        <LibraryPicker
          kind="material"
          returnFocus={backToArticle}
          onClose={() => setDialog(null)}
          onPickMaterial={(card) => {
            changeChoice({ way: "library", picked: pickedOf(card), title: "", text: "" });
            setNeedMaterial(false);
            setDialog(null);
          }}
        />
      )}
      {dialog?.slot === "article" && dialog.way !== "library" && (
        <AttachDialog
          way={dialog.way}
          pasted={choice?.way === "paste" ? { title: choice.title, text: choice.text } : undefined}
          returnFocus={backToArticle}
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            changeChoice(next);
            setError(null);
            setNeedMaterial(false);
            setDialog(null);
          }}
        />
      )}
      {dialog?.slot === "edit-text" && (
        <MaterialTextDialog
          materialId={dialog.id}
          from="home"
          returnFocus={backToArticle}
          onClose={() => setDialog(null)}
          onSaved={textEdited}
          otherWay={{ label: CHANGE_MATERIAL, onClick: () => setDialog({ slot: "article", way: "library" }) }}
        />
      )}
      {dialog?.slot === "pick-paragraphs" && (
        <ParagraphPickerDialog
          materialId={dialog.id}
          initial={selection}
          returnFocus={backToArticle}
          onClose={() => setDialog(null)}
          onSave={(chosen) => setSelection(chosen)}
        />
      )}
      {dialog?.slot === "sample" && dialog.way === "upload" && (
        <AttachDialog
          way="upload"
          purpose="worksheet_sample"
          returnFocus={backToSample}
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            if (next.picked) chooseSample({ kind: "material", material: next.picked });
          }}
        />
      )}
      {dialog?.slot === "sample" && dialog.way === "template" && (
        <LibraryPicker
          kind="template"
          returnFocus={backToSample}
          onClose={() => setDialog(null)}
          onPickTemplate={(card) => chooseSample(templateSample(card))}
        />
      )}
    </>
  );
}

