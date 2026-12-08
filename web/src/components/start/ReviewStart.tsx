import { useCallback, useEffect, useId, useRef, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { MaterialDetail, Unit } from "../../api/types";
import {
  DRAFT_LAYOUT_WAIT,
  DRAFT_OCR_EMPTY,
  DRAFT_OCR_FAILED,
  DRAFT_OCR_OFF,
  DRAFT_PDF_PRIVACY,
  draftLayoutLine,
} from "../../lib/draftReview";
import { emptyHomeDraft, saveHomeDraft, type HomeDraft } from "../../lib/longMaterial";
import { canRunOcr, ocrFailed, ocrOpen } from "../../lib/ocr";
import {
  HINT_ARTICLE_LIBRARY,
  HINT_ARTICLE_PASTE,
  HINT_ARTICLE_UPLOAD,
  NO_EDIT,
  ROW_ARTICLE_MIMIC,
  ROW_TOOL,
  STEP_CONFIRM,
  currentChoiceLine,
  stepLine,
  type StepKey,
} from "../../lib/start";
import {
  HINT_REVIEW_PASTE,
  HINT_REVIEW_UPLOAD,
  REVIEW_ARTICLE_Q,
  REVIEW_CONFIRM_Q,
  REVIEW_DRAFT_Q,
  REVIEW_FILE_LABEL,
  REVIEW_GO,
  REVIEW_GOING,
  REVIEW_HISTORY_LINK,
  REVIEW_INTRO,
  REVIEW_NAME,
  REVIEW_PASTE,
  REVIEW_PASTE_USE,
  REVIEW_PASTED,
  REVIEW_TEXT_HINT,
  REVIEW_TEXT_LABEL,
  REVIEW_TITLE_LABEL,
  REVIEW_TITLE_OPTIONAL,
  REVIEW_UNIT_HINT,
  REVIEW_UNIT_LABEL,
  REVIEW_UNIT_NONE,
  REVIEW_UNIT_OPTIONAL,
  REVIEW_UNREADABLE,
  REVIEW_UPLOAD,
  REVIEW_UPLOADING,
  REVIEW_WRONG_FILE,
  ROW_DRAFT,
  clearReviewDraft,
  emptyReviewDraft,
  loadReviewDraft,
  saveReviewDraft,
  type ReviewDraft,
} from "../../lib/reviewStart";
import { scrollToEl } from "../../lib/scroll";
import { useWorksheetActivity } from "../../lib/useWorksheetActivity";
import { Dialog, DialogCancel, useDialogGuard } from "../Dialog";
import { ErrorText, Loading } from "../common";
import { LibraryPicker, pickedOf } from "../library/LibraryPicker";
import { ARTICLE_WAYS, AttachDialog, PrivacyReminder, choiceTitle, type AttachWay } from "../material/AttachDialog";
import { materialFields } from "../material/MaterialChooser";
import { OcrFollow } from "../material/Ocr";
import { StartAnswers, StartCard, StartOption, StartOptions } from "./StartCard";

type ReviewStep = "draft" | "article" | "confirm";

type ReviewDialog = { slot: "paste" } | { slot: "article"; way: AttachWay };

type ReviewRow = { key: StepKey; label: string; value: string };

/** The questions in the order they are asked; 最後確認 is the last card. */
const STEPS: readonly ReviewStep[] = ["draft", "article", "confirm"];

const ARTICLE_HINT: Record<AttachWay, string> = {
  upload: HINT_ARTICLE_UPLOAD,
  library: HINT_ARTICLE_LIBRARY,
  paste: HINT_ARTICLE_PASTE,
};

/** 貼上初稿: the two fields of the old form, in the dialog the window opens. */
function PasteForm({
  initial,
  onUse,
}: {
  initial: { title: string; text: string };
  onUse: (title: string, text: string) => void;
}) {
  const ids = useId();
  const [title, setTitle] = useState(initial.title);
  const [text, setText] = useState(initial.text);
  // Typed words are never lost by accident: closing the dialog asks first.
  useDialogGuard({ dirty: title !== initial.title || text !== initial.text });
  return (
    <form
      className="draft-review-field"
      onSubmit={(event) => {
        event.preventDefault();
        if (text.trim() !== "") onUse(title, text);
      }}
    >
      <label className="field-label" htmlFor={`${ids}-title`}>
        {REVIEW_TITLE_LABEL} <span className="optional-label">{REVIEW_TITLE_OPTIONAL}</span>
      </label>
      <input id={`${ids}-title`} value={title} maxLength={200} onChange={(event) => setTitle(event.target.value)} />
      <label className="field-label" htmlFor={`${ids}-text`}>
        {REVIEW_TEXT_LABEL}
      </label>
      <textarea
        id={`${ids}-text`}
        rows={9}
        value={text}
        aria-describedby={`${ids}-hint`}
        onChange={(event) => setText(event.target.value)}
      />
      <p className="field-hint" id={`${ids}-hint`}>
        {REVIEW_TEXT_HINT}
      </p>
      <div className="button-row">
        <button type="submit" className="primary-button" disabled={text.trim() === ""}>
          {REVIEW_PASTE_USE}
        </button>
        <DialogCancel />
      </div>
    </form>
  );
}

/**
 * 「幫我檢核初稿」 asked inside the home page's chat window (issue #321): the same three questions
 * the old form asked, one at a time. What is sent is exactly what that form sent.
 */
export function ReviewStart({
  units,
  restore,
  onLeave,
}: {
  units: Unit[] | null;
  /** What the tool starts from when the entry has no review draft of its own (改 on 要做什麼). */
  restore?: HomeDraft | null;
  /** 改 on 要做什麼: back to the window's first question. */
  onLeave: (draft: HomeDraft) => void;
}) {
  const ids = useId();
  const navigate = useNavigate();
  const location = useLocation();
  // The entry's own kept draft first: it is newer than the words the window carried here.
  const [draft, setDraft] = useState<ReviewDraft>(() => {
    const saved = loadReviewDraft(location.key);
    if (saved) return saved;
    return { ...emptyReviewDraft(), article: restore?.choice ?? null, text: restore?.text ?? "" };
  });
  /** The answered row whose card is open again (「改」). */
  const [editing, setEditing] = useState<StepKey | null>(null);
  const [dialog, setDialog] = useState<ReviewDialog | null>(null);
  const [busy, setBusy] = useState(false);
  const [uploading, setUploading] = useState(false);
  /** What the draft question says: a wrong extension, a failed request, a file Manna cannot read. */
  const [uploadError, setUploadError] = useState<string | null>(null);
  /** What the last question says: the submit's own failure. */
  const [error, setError] = useState<string | null>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  /** What had the focus when a dialog opened: it gets it back when the dialog closes without a choice. */
  const openerRef = useRef<HTMLElement | null>(null);
  /** The review was created: the kept draft must not be written back (Back would offer it again). */
  const startedRef = useRef(false);
  useWorksheetActivity();

  // The uploaded file exists only while the method is upload: a pasted draft never shows its progress.
  const source = draft.method === "upload" ? draft.source : null;
  const draftNote = draft.method === "upload" ? draft.draftNote : null;
  const ocrReading = source !== null && ocrOpen(source.ocr);
  const ocrDown = source !== null && ocrFailed(source.ocr);
  // Over the review's limit already (`draft_note`): said now, not after a submit.
  const tooLong = draftNote?.reason === "too_long";
  const sourceReady =
    source !== null &&
    source.text_status === "ready" &&
    !source.text_truncated &&
    !ocrReading &&
    !tooLong;
  const fromFileText = sourceReady && source !== null && canRunOcr(source) && source.text_source !== "ocr";
  // Why the file's own text is cut: the server's reason first; a run that read nothing is done.
  const fileTextLine =
    draftNote?.message ??
    (ocrDown ? DRAFT_OCR_FAILED : source?.ocr?.status === "done" ? DRAFT_OCR_EMPTY : DRAFT_OCR_OFF);
  // A file Manna cannot read at all keeps the question open, and says why.
  const refused =
    source !== null &&
    !ocrOpen(source.ocr) &&
    !(source.text_status === "ready" && !source.text_truncated && draftNote?.reason !== "too_long");
  // A failed run says why itself (OcrFollow carries the reason and 再試一次).
  const refusedLine =
    refused && !ocrDown
      ? draftNote?.reason === "too_long"
        ? draftNote.message
        : REVIEW_UNREADABLE
      : null;

  const draftAnswered =
    (draft.method === "paste" && draft.draft.trim() !== "") ||
    (draft.method === "upload" && source !== null && !refused);
  const passage = draft.article ? materialFields(draft.article) : null;
  const draftInput =
    draft.method === "paste" && draft.draft.trim() !== ""
      ? { draft: { title: draft.title, text: draft.draft } }
      : sourceReady && source
        ? { source_material_id: source.id }
        : null;
  // A kept unit is sent while the list is still loading; once loaded, one that is gone sends nothing.
  const unitId =
    draft.unit === ""
      ? null
      : units === null || units.some((entry) => String(entry.id) === draft.unit)
        ? Number(draft.unit)
        : null;

  function answered(step: ReviewStep): boolean {
    if (step === "draft") return draftAnswered;
    if (step === "article") return draft.article !== null;
    return false;
  }

  /** The step reopened with 改, while it is still one of this tool's questions. */
  const editingStep: ReviewStep | null =
    editing === "draft" || editing === "article" || editing === "confirm" ? editing : null;
  const current = editingStep ?? (STEPS.find((s) => !answered(s)) ?? null);

  function rowOf(step: ReviewStep): ReviewRow | null {
    if (step === "draft") {
      if (!draftAnswered) return null;
      const value =
        draft.method === "upload" && source ? (source.filename ?? source.title) : draft.title.trim() || REVIEW_PASTED;
      return { key: "draft", label: ROW_DRAFT, value };
    }
    if (step === "article") {
      return draft.article
        ? { key: "article", label: ROW_ARTICLE_MIMIC, value: choiceTitle(draft.article) }
        : null;
    }
    return null;
  }

  // 「要做什麼」 is always the first row while a tool is chosen, also while a later row is edited.
  const rows: ReviewRow[] = [
    { key: "tool", label: ROW_TOOL, value: REVIEW_NAME },
    ...(current === null
      ? []
      : STEPS.slice(0, STEPS.indexOf(current)).flatMap((step) => {
          const row = answered(step) ? rowOf(step) : null;
          return row ? [row] : [];
        })),
  ];

  function stepLineOf(step: ReviewStep): string {
    if (step === "confirm") return STEP_CONFIRM;
    return stepLine(step === "draft" ? 1 : 2, 2);
  }

  // Kept per history entry: Back finds the window as it was, even after it was left for a review.
  useEffect(() => {
    if (startedRef.current) return;
    saveReviewDraft(location.key, draft);
  }, [location.key, draft]);

  // Focus follows what is on screen: the new question is read out and brought into view (never on
  // the first one).
  const seen = useRef<ReviewStep | null>(null);
  useEffect(() => {
    const previous = seen.current;
    seen.current = current;
    if (current === null || previous === null || previous === current) return;
    const el = headingRef.current;
    if (!el) return;
    el.focus({ preventScroll: true });
    scrollToEl(el, "center");
  }, [current]);

  /** A dialog opens: what had the focus is remembered, so closing it without choosing gives it back. */
  function openDialog(next: ReviewDialog, opener: Element | null = document.activeElement) {
    // Safari and Firefox on macOS leave the focus on the body after a click: only a real control is
    // remembered, so anything else falls back to the card's heading.
    const control = opener instanceof HTMLElement && opener !== document.body && !opener.matches(":disabled");
    openerRef.current = control ? opener : null;
    setDialog(next);
  }

  const returnFocus = useCallback(() => {
    const opener = openerRef.current;
    if (opener?.isConnected) return opener;
    return headingRef.current;
  }, []);

  /** 上傳 Word／PDF: the hidden file input does the picking, so the option only clicks it. */
  function pickFile() {
    fileRef.current?.click();
  }

  function setSource(next: MaterialDetail) {
    // Only the file it belongs to: a run still going when she pasted a draft must not put it back.
    setDraft((now) => (now.method === "upload" && now.source?.id === next.id ? { ...now, source: next } : now));
  }

  async function upload(file: File) {
    // One file at a time: a second pick while the first runs would end the wait too early.
    if (uploading) return;
    setUploadError(null);
    if (!/\.(docx|pdf)$/i.test(file.name)) {
      setUploadError(REVIEW_WRONG_FILE);
      return;
    }
    setUploading(true);
    try {
      const uploaded = await api.uploadLibraryMaterial(file, { read_layout: true });
      const note = uploaded.draft_note ?? null;
      // A file refused at once is not stored: the draft she had stays, and the reason is said here.
      const unusable =
        !ocrOpen(uploaded.ocr) &&
        !(uploaded.text_status === "ready" && !uploaded.text_truncated && note?.reason !== "too_long");
      if (unusable) {
        setUploadError(note?.reason === "too_long" ? note.message : REVIEW_UNREADABLE);
        // The question did not change: the disabled option buttons gave the focus to the body.
        headingRef.current?.focus({ preventScroll: true });
        return;
      }
      setDraft((now) => ({ ...now, method: "upload", source: uploaded, draftNote: note }));
      setUploadError(null);
      setEditing(null);
    } catch (err) {
      setUploadError(errorMessage(err));
      headingRef.current?.focus({ preventScroll: true });
    } finally {
      setUploading(false);
    }
  }

  async function submit() {
    if (busy || uploading || ocrReading || !passage || !draftInput) return;
    setBusy(true);
    setError(null);
    try {
      const { id: reviewId } = await api.draftReviews.create({ ...passage, ...draftInput, unit_id: unitId });
      // The review exists now: Back must not offer the same check again, and the home draft written
      // below makes Back open 「今天想準備什麼？」 without taking the focus.
      startedRef.current = true;
      clearReviewDraft(location.key);
      saveHomeDraft(location.key, { ...emptyHomeDraft(), text: draft.text, choice: null, clicked: null });
      let startError = "";
      try {
        await api.draftReviews.check(reviewId, 1);
      } catch (err) {
        startError = errorMessage(err);
      }
      navigate(`/draft-reviews/${reviewId}`, { state: { startError } });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const quietRow =
    editingStep !== null && current === editingStep ? (
      <div className="start-quiet">
        <button
          type="button"
          className="text-link is-plain"
          onClick={() => {
            setEditing(null);
            setUploadError(null);
          }}
        >
          {NO_EDIT}
        </button>
      </div>
    ) : null;

  function draftCard() {
    return (
      <StartCard step={stepLineOf("draft")} title={REVIEW_DRAFT_Q} headingRef={headingRef}>
        <p className="quiet-note">{REVIEW_INTRO}</p>
        <StartOptions label={REVIEW_DRAFT_Q}>
          <StartOption
            title={REVIEW_PASTE}
            hint={HINT_REVIEW_PASTE}
            disabled={busy || uploading}
            onClick={() => openDialog({ slot: "paste" })}
          />
          <StartOption
            title={REVIEW_UPLOAD}
            hint={HINT_REVIEW_UPLOAD}
            disabled={busy || uploading}
            onClick={pickFile}
          />
        </StartOptions>
        <input
          ref={fileRef}
          className="sr-only"
          type="file"
          accept=".docx,.pdf"
          tabIndex={-1}
          aria-hidden="true"
          disabled={busy || uploading}
          aria-label={REVIEW_FILE_LABEL}
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = "";
            if (file) void upload(file);
          }}
        />
        <p className="quiet-note">{DRAFT_PDF_PRIVACY}</p>
        <Link className="text-link" to="/draft-reviews">
          {REVIEW_HISTORY_LINK}
        </Link>
        {dialog === null && <PrivacyReminder />}
        <ErrorText message={uploadError} />
        {refused && ocrDown && source !== null && (
          <OcrFollow key={source.id} material={source} line={draftLayoutLine} onDone={setSource} onUpdate={setSource} />
        )}
        <ErrorText message={refusedLine} />
        {uploading && <Loading label={REVIEW_UPLOADING} />}
        {quietRow}
      </StartCard>
    );
  }

  function articleCard() {
    return (
      <StartCard step={stepLineOf("article")} title={REVIEW_ARTICLE_Q} headingRef={headingRef}>
        {editingStep === "article" && draft.article && (
          <p className="quiet-note">{currentChoiceLine(choiceTitle(draft.article))}</p>
        )}
        <StartOptions label={REVIEW_ARTICLE_Q}>
          {ARTICLE_WAYS.map(([way, label]) => (
            <StartOption
              key={way}
              title={label}
              hint={ARTICLE_HINT[way]}
              disabled={busy}
              onClick={() => openDialog({ slot: "article", way })}
            />
          ))}
        </StartOptions>
        {dialog === null && <PrivacyReminder />}
        {quietRow}
      </StartCard>
    );
  }

  function confirmCard() {
    return (
      <StartCard step={STEP_CONFIRM} title={REVIEW_CONFIRM_Q} headingRef={headingRef}>
        <div className="start-confirm">
          {units !== null && units.length > 0 && (
            <div className="draft-review-field">
              <label className="field-label" htmlFor={`${ids}-unit`}>
                {REVIEW_UNIT_LABEL} <span className="optional-label">{REVIEW_UNIT_OPTIONAL}</span>
              </label>
              <select
                id={`${ids}-unit`}
                value={draft.unit}
                disabled={busy}
                aria-describedby={`${ids}-unit-hint`}
                onChange={(event) => setDraft((now) => ({ ...now, unit: event.target.value }))}
              >
                <option value="">{REVIEW_UNIT_NONE}</option>
                {units.map((entry) => (
                  <option key={entry.id} value={entry.id}>
                    {entry.title}
                  </option>
                ))}
              </select>
              <p className="field-hint" id={`${ids}-unit-hint`}>
                {REVIEW_UNIT_HINT}
              </p>
            </div>
          )}
          {source !== null && (ocrReading || ocrDown) && (
            <OcrFollow key={source.id} material={source} line={draftLayoutLine} onDone={setSource} onUpdate={setSource} />
          )}
          {ocrReading && <p className="field-hint">{DRAFT_LAYOUT_WAIT}</p>}
          {fromFileText && <p className="field-hint">{fileTextLine}</p>}
          <ErrorText message={error} />
          <div className="start-go">
            <button
              type="button"
              className="primary-button"
              disabled={busy || uploading || ocrReading}
              onClick={() => void submit()}
            >
              {busy ? REVIEW_GOING : REVIEW_GO}
            </button>
          </div>
        </div>
        {quietRow}
      </StartCard>
    );
  }

  const card =
    current === "draft" ? draftCard() : current === "article" ? articleCard() : current === "confirm" ? confirmCard() : null;

  return (
    <>
      <StartAnswers
        rows={rows}
        disabled={busy}
        onEdit={(key) => {
          if (key === "tool") {
            clearReviewDraft(location.key);
            onLeave({ ...emptyHomeDraft(), text: draft.text, choice: draft.article });
            return;
          }
          setEditing(key);
        }}
      />
      {card}

      {dialog?.slot === "paste" && (
        <Dialog title={REVIEW_PASTE} returnFocus={returnFocus} onClose={() => setDialog(null)}>
          <PasteForm
            initial={{ title: draft.title, text: draft.draft }}
            onUse={(title, text) => {
              // A pasted draft has no file: the uploaded one is dropped, not kept in storage.
              setDraft((now) => ({ ...now, method: "paste", title, draft: text, source: null, draftNote: null }));
              setError(null);
              setUploadError(null);
              setDialog(null);
              setEditing(null);
            }}
          />
        </Dialog>
      )}
      {dialog?.slot === "article" && dialog.way === "library" && (
        <LibraryPicker
          kind="material"
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onPickMaterial={(card) => {
            setDraft((now) => ({ ...now, article: { way: "library", picked: pickedOf(card), title: "", text: "" } }));
            setError(null);
            setDialog(null);
            setEditing(null);
          }}
        />
      )}
      {dialog?.slot === "article" && dialog.way !== "library" && (
        <AttachDialog
          way={dialog.way}
          pasted={draft.article?.way === "paste" ? draft.article : undefined}
          returnFocus={returnFocus}
          onClose={() => setDialog(null)}
          onChoice={(next) => {
            setDraft((now) => ({ ...now, article: next }));
            setError(null);
            setDialog(null);
            setEditing(null);
          }}
        />
      )}
    </>
  );
}
