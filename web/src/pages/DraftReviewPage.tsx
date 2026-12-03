import { shortDateTime } from "../lib/time";
import { useEffect,useId,useRef,useState,type FormEvent } from "react";
import { Link,useLocation,useNavigate,useParams } from "react-router";
import { api,errorMessage } from "../api/client";
import {
  type DraftBlockEdit,type DraftCheckItem,type DraftDecision,type DraftEvidence,type DraftFixAt,
  type DraftReview,type DraftReviewStart,type DraftSummary,
} from "../api/types";
import type { DraftUploadNote,MaterialDetail,Unit } from "../api/types";
import { Dialog } from "../components/Dialog";
import { OncePerPage } from "../components/OncePerPage";
import { usePopover } from "../components/Popover";
import { ErrorText,Loading } from "../components/common";
import { LibraryPicker,pickedOf } from "../components/library/LibraryPicker";
import {
  ARTICLE_WAYS,AttachDialog,AttachMenu,MaterialChip,PrivacyReminder,choiceTitle,type AttachWay,
} from "../components/material/AttachDialog";
import { materialFields,type MaterialChoice } from "../components/material/MaterialChooser";
import { MaterialContent } from "../components/material/MaterialViewer";
import { OcrFollow } from "../components/material/Ocr";
import {
  DRAFT_LAYOUT_WAIT,DRAFT_OCR_EMPTY,DRAFT_OCR_FAILED,DRAFT_OCR_OFF,DRAFT_PDF_PRIVACY,DRAFT_REVIEW_TITLE,draftLayoutLine,
} from "../lib/draftReview";
import { RATING_LABEL } from "../lib/prep";
import { ATTACH_LESSON_TEXT } from "../lib/create";
import { canRunOcr,ocrFailed,ocrOpen } from "../lib/ocr";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";
import { draftEditKey,DRAFT_EDIT_PREFIX,readJson,removeStoredWithPrefix,writeJson,writeStored } from "../lib/storage";
import { usePoll } from "../lib/usePoll";

function OpenForm() {
  useWorksheetActivity();
  const id = useId();
  const location = useLocation();
  const navigate = useNavigate();
  const initial = location.state as DraftReviewStart | null;
  const [article, setArticle] = useState<MaterialChoice | null>(initial?.article ?? null);
  const [paragraphIds, setParagraphIds] = useState<string[] | null>(initial?.paragraphIds ?? null);
  const [attach, setAttach] = useState<AttachWay | null>(null);
  const attachMenu = usePopover();
  const [units, setUnits] = useState<Unit[]>([]);
  const [history, setHistory] = useState<DraftSummary[]>([]);
  const [unit, setUnit] = useState("");
  const [historyError, setHistoryError] = useState("");
  const [unitError, setUnitError] = useState("");
  const [method, setMethod] = useState<"paste" | "upload">("paste");
  const [title, setTitle] = useState("");
  const [draft, setDraft] = useState("");
  const [source, setSource] = useState<MaterialDetail | null>(null);
  const [draftNote, setDraftNote] = useState<DraftUploadNote | null>(null);
  const [uploading, setUploading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    void api.listUnits().then((value) => current && setUnits(value))
      .catch((err: unknown) => current && setUnitError(errorMessage(err)));
    void api.draftReviews.list().then((value) => current && setHistory(value))
      .catch((err: unknown) => current && setHistoryError(errorMessage(err)));
    return () => { current = false; };
  }, []);

  const passage = article && materialFields(article);
  // A PDF draft is read by OCR first; when that run fails the server cuts the file's own text as
  // before, so only a run still going holds the form back.
  const ocrReading = !!source && ocrOpen(source.ocr);
  const ocrDown = !!source && ocrFailed(source.ocr);
  // Over the review's limit already (`draft_note`): said now, not after a submit.
  const tooLong = draftNote?.reason === "too_long";
  const sourceReady = source?.text_status === "ready" && !source.text_truncated && !ocrReading && !tooLong;
  const fromFileText = sourceReady && canRunOcr(source) && source.text_source !== "ocr";
  // Why the file's own text is cut: the server's reason first; a run that read nothing is done.
  const fileTextLine = draftNote?.message
    ?? (ocrDown ? DRAFT_OCR_FAILED : source?.ocr?.status === "done" ? DRAFT_OCR_EMPTY : DRAFT_OCR_OFF);
  const draftInput = method === "paste"
    ? draft.trim() && { draft: { title, text: draft } }
    : sourceReady && { source_material_id: source.id };

  async function upload(file: File) {
    setError("");
    setSource(null);
    setDraftNote(null);
    if (!/\.(docx|pdf)$/i.test(file.name)) {
      setError("請選 Word（.docx）或 PDF 檔。");
      return;
    }
    setUploading(true);
    try {
      const uploaded = await api.uploadLibraryMaterial(file, { read_layout: true });
      setSource(uploaded);
      setDraftNote(uploaded.draft_note ?? null);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setUploading(false);
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!passage || !draftInput || busy || uploading) return;
    setBusy(true);
    setError("");
    try {
      const articleInput = "material_id" in passage && paragraphIds ? { ...passage, paragraph_ids: paragraphIds } : passage;
      const { id: reviewId } = await api.draftReviews.create({ ...articleInput, ...draftInput, unit_id: unit ? Number(unit) : null });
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

  function takeArticle(next: MaterialChoice) {
    setArticle(next);
    setParagraphIds(null);
    setAttach(null);
    setError("");
  }

  return (
    <div className="draft-review-page">
      <header>
        <Link className="text-link is-plain" to="/">回首頁</Link>
        <h1>{DRAFT_REVIEW_TITLE}</h1>
        <p>用 SIOP 檢核自己寫的學習單。這是給你的建議，不是評分。</p>
      </header>
      <form className="draft-review-panel draft-review-setup" onSubmit={(event) => void submit(event)}>
        <div className="button-row">
          <AttachMenu id={`${id}-attach`} label={ATTACH_LESSON_TEXT} icon="paperclip" menu={attachMenu}
            ways={ARTICLE_WAYS} disabled={busy} onPick={setAttach} />
          {article && <MaterialChip title={choiceTitle(article)}
            meta={paragraphIds ? `選了 ${paragraphIds.length} 段` : undefined}
            disabled={busy} onRemove={() => { setArticle(null); setParagraphIds(null); }} />}
        </div>
        <div className="draft-review-field">
          <label className="field-label" htmlFor={`${id}-unit`}>對照單元 <span className="optional-label">可以不選</span></label>
          <select id={`${id}-unit`} value={unit} disabled={busy} onChange={(event) => setUnit(event.target.value)}>
            <option value="">不指定單元</option>
            {units.map((entry) => <option key={entry.id} value={entry.id}>{entry.title}</option>)}
          </select>
          <p className="field-hint">選了單元，就會用該單元已填寫的 CoRe 對照目標、教學流程和評量。</p>
          <ErrorText message={unitError} />
        </div>
        <fieldset className="draft-review-method">
          <legend>學習單初稿</legend>
          <label><input type="radio" name={`${id}-method`} checked={method === "paste"} disabled={busy}
            onChange={() => setMethod("paste")} /> 貼上初稿</label>
          <label><input type="radio" name={`${id}-method`} checked={method === "upload"} disabled={busy}
            onChange={() => setMethod("upload")} /> 上傳 Word／PDF</label>
        </fieldset>
        {method === "paste" ? (
          <div className="draft-review-field">
            <label className="field-label" htmlFor={`${id}-title`}>初稿標題 <span className="optional-label">可以不填</span></label>
            <input id={`${id}-title`} value={title} maxLength={200} disabled={busy}
              onChange={(event) => setTitle(event.target.value)} />
            <label className="field-label" htmlFor={`${id}-draft`}>初稿文字</label>
            <textarea id={`${id}-draft`} rows={9} value={draft} disabled={busy}
              aria-describedby={`${id}-paste-hint`} onChange={(event) => setDraft(event.target.value)} />
            <p id={`${id}-paste-hint`} className="field-hint">空一行會開始新區塊。初稿最多 16,000 字。</p>
          </div>
        ) : (
          <div className="draft-review-field">
            <label className="field-label" htmlFor={`${id}-file`}>初稿檔案（.docx 或 .pdf）</label>
            <input id={`${id}-file`} type="file" accept=".docx,.pdf" disabled={busy || uploading}
              aria-describedby={`${id}-file-hint ${id}-file-reading`}
              onChange={(event) => {
                const file = event.currentTarget.files?.[0];
                event.currentTarget.value = "";
                if (file) void upload(file);
              }} />
            <p id={`${id}-file-hint`} className="field-hint">
              會依大題（例如「一、」「Part A」「Warm-up」）分成區塊，表格整張算一塊，送出後可以再調整。初稿最多 16,000 字。
            </p>
            <p id={`${id}-file-reading`} className="field-hint">{DRAFT_PDF_PRIVACY}</p>
            {uploading && <Loading label="上傳初稿中…" />}
            {source && <p className="meta">{source.filename ?? source.title}</p>}
            {source && (ocrReading || ocrDown) && <OcrFollow key={source.id} material={source}
              line={draftLayoutLine} onDone={setSource} onUpdate={setSource} />}
            {ocrReading && <p className="field-hint">{DRAFT_LAYOUT_WAIT}</p>}
            {fromFileText && <p className="field-hint">{fileTextLine}</p>}
            {tooLong && <ErrorText message={draftNote.message} />}
            {source && !ocrReading && !ocrDown && !sourceReady && !tooLong &&
              <ErrorText message="這份檔案沒有完整的可讀文字，請換一份檔案或貼上初稿。" />}
          </div>
        )}
        {!attach && <PrivacyReminder />}
        <ErrorText message={error} />
        <div className="button-row">
          <button className="primary-button" disabled={busy || uploading || !passage || !draftInput}>
            {busy ? "送出中…" : "儲存初稿並檢核"}
          </button>
        </div>
      </form>
      {(history.length > 0 || historyError) && (
        <section aria-labelledby={`${id}-history`}>
          <h2 id={`${id}-history`}>我的初稿檢核</h2>
          <ErrorText message={historyError} />
          <ul className="rows is-compact">
            {history.map((entry) => (
              <li className="row" key={entry.id}>
                <Link to={`/draft-reviews/${entry.id}`}>{entry.title}</Link>
                <span className="meta">{shortDateTime(entry.created_at)}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {attach === "library" && (
        <LibraryPicker kind="material" returnFocus={() => attachMenu.triggerRef.current} onClose={() => setAttach(null)}
          onPickMaterial={(card) => takeArticle({ way: "library", picked: pickedOf(card), title: "", text: "" })} />
      )}
      {attach && attach !== "library" && (
        <AttachDialog way={attach} pasted={article?.way === "paste" ? article : undefined}
          returnFocus={() => attachMenu.triggerRef.current} onClose={() => setAttach(null)} onChoice={takeArticle} />
      )}
    </div>
  );
}

export function DraftReviewOpenPage() {
  useDocumentTitle(DRAFT_REVIEW_TITLE);
  return <OncePerPage><OpenForm /></OncePerPage>;
}

const DECISIONS = {
  revise: "我會修改",
  keep: "保留原設計",
  not_applicable: "不適用",
} satisfies Record<DraftDecision["choice"], string>;


const MAX_BLOCKS = 60;

/**
 * Brings `target` into view by scrolling only the panel that holds it. On wide screens each panel
 * has its own scrollbar, so the page and the panel the teacher is reading stay where they are;
 * on one column the panels do not scroll and the page does, as it always did.
 */
function scrollToTarget(target: HTMLElement) {
  const panel = target.closest<HTMLElement>(".draft-review-panel");
  if (!panel || !/auto|scroll/.test(getComputedStyle(panel).overflowY)) {
    target.scrollIntoView?.({ block: "center" });
    return;
  }
  // The panel's heading row sticks over the top of what scrolls, so centre in what is left.
  const head = panel.querySelector<HTMLElement>(".draft-review-panel-head")?.offsetHeight ?? 0;
  const room = panel.clientHeight - head;
  const height = target.getBoundingClientRect().height;
  const offset = target.getBoundingClientRect().top - panel.getBoundingClientRect().top - panel.clientTop + panel.scrollTop;
  panel.scrollTop = Math.max(0, height < room ? offset - head - (room - height) / 2 : offset - head - 8);
}

/** The blocks being edited, kept so a closed tab or a reload does not lose them. */
function storedEdit(reviewId: number, version: number): Omit<LocalEdit, "key">[] | null {
  const value = readJson(draftEditKey(reviewId, version));
  if (!Array.isArray(value) || !value.length || value.length > MAX_BLOCKS) return null;
  const blocks: Omit<LocalEdit, "key">[] = [];
  for (const entry of value as unknown[]) {
    const block = entry as Partial<LocalEdit> | null;
    if (typeof block?.text !== "string" || typeof block.from !== "number" && block.from !== null
      || typeof block.page !== "number" && block.page !== null) return null;
    blocks.push({ text: block.text, from: block.from, page: block.page });
  }
  return blocks;
}

/** Where the check suggests the change, apart from the evidence it saw. A position only. */
function fixLabel(fix: DraftFixAt): string {
  return fix.place === "in"
    ? `建議改在區塊 ${fix.block}`
    : `建議在區塊 ${fix.block} ${fix.place === "before" ? "前" : "後"}新增一塊`;
}

/**
 * The items still open, placed on the draft: by the block to change, and by the gap to add a
 * block in (0 is before the first block, `blockCount` after the last).
 */
function placeFixes(blockCount: number, items: DraftCheckItem[]) {
  const letters = Array.from({ length: blockCount }, (_, index) => blockLetter(index));
  const inBlock = new Map<string, DraftCheckItem[]>();
  const inserts = new Map<number, DraftCheckItem[]>();
  for (const item of items) {
    const fix = item.fix_at;
    const at = fix ? letters.indexOf(fix.block) : -1;
    if (!fix || at < 0 || item.rating === "met") continue;
    if (fix.place === "in") {
      inBlock.set(fix.block, [...(inBlock.get(fix.block) ?? []), item]);
    } else {
      const gap = fix.place === "before" ? at : at + 1;
      inserts.set(gap, [...(inserts.get(gap) ?? []), item]);
    }
  }
  return { inBlock, inserts };
}

function ItemDecisions({ item, previous, label, onSave }: {
  item: string;
  previous?: DraftDecision;
  label: string;
  onSave: (decision: DraftDecision) => Promise<void>;
}) {
  const id = useId();
  const [keepOpen, setKeepOpen] = useState(false);
  const [reason, setReason] = useState(previous?.reason ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function save(choice: DraftDecision["choice"]) {
    setBusy(true);
    setError("");
    try {
      await onSave({ item_id: item, choice, reason: choice === "keep" ? reason.trim() : "" });
      setKeepOpen(false);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="draft-review-decisions" role="group" aria-label={`處理 ${label}`}>
      <div className="button-row">
        {(Object.keys(DECISIONS) as DraftDecision["choice"][]).map((choice) => (
          <button key={choice} type="button" className="chip is-small" aria-pressed={previous?.choice === choice}
            disabled={busy} onClick={() => {
              if (choice === "keep") {
                setReason(previous?.reason ?? "");
                setKeepOpen(true);
              } else {
                void save(choice);
              }
            }}>{DECISIONS[choice]}</button>
        ))}
      </div>
      {previous && <p className="meta" role="status">已記錄：{DECISIONS[previous.choice]}{previous.reason && `（${previous.reason}）`}</p>}
      {keepOpen && (
        <form className="draft-review-field" onSubmit={(event) => { event.preventDefault(); void save("keep"); }}>
          <label htmlFor={id} className="field-label">保留理由（一句話）</label>
          <input id={id} value={reason} maxLength={240} disabled={busy}
            onChange={(event) => setReason(event.target.value)} />
          <div className="button-row">
            <button className="primary-button" disabled={busy || !reason.trim()}>儲存理由</button>
            <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setKeepOpen(false)}>取消</button>
          </div>
        </form>
      )}
      <ErrorText message={error} />
    </div>
  );
}

function blockLetter(index: number): string {
  const letter = String.fromCharCode(65 + index % 26);
  return index < 26 ? letter : `${letter}${Math.floor(index / 26) + 1}`;
}

type LocalEdit = DraftBlockEdit & { key: number; page: number | null };

export const draftReviewConfig = { pollMs: 1500, retryMs: 3000 };

function Review({ reviewId }: { reviewId: number }) {
  const location = useLocation();
  const navigate = useNavigate();
  const id = useId();
  const [detail, setDetail] = useState<DraftReview | null>(null);
  const [selection, setSelection] = useState<{ version?: number; check?: number }>({});
  const [highlight, setHighlight] = useState<{ block: string; line: number } | null>(null);
  /** The check item, and the place on the draft (「block:B」 or 「insert:0」), last brought into view. */
  const [spot, setSpot] = useState<string | null>(null);
  const [place, setPlace] = useState<string | null>(null);
  const itemHeads = useRef(new Map<string, HTMLElement>());
  const markers = useRef(new Map<number, HTMLElement>());
  const [edit, setEdit] = useState<LocalEdit[] | null>(null);
  /** The editor was opened with blocks kept from an earlier visit. */
  const [restored, setRestored] = useState(false);
  const restoreChecked = useRef(false);
  /** The version just saved: once it is shown, the item being worked on is brought back into view. */
  const keepSpotFor = useRef<number | null>(null);
  const nextKey = useRef(0);
  const focus = useRef(new Map<string, HTMLElement>());
  // What to focus once the editor is on screen. Run after the commit, not in a requestAnimationFrame,
  // which can fire before React swaps the read-only blocks for textareas and focus a node about to go.
  const afterEditOpens = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (!edit || !afterEditOpens.current) return;
    const run = afterEditOpens.current;
    afterEditOpens.current = null;
    run();
  }, [edit]);
  const originalButton = useRef<HTMLButtonElement>(null);
  const [showOriginal, setShowOriginal] = useState(false);
  const [showConvert, setShowConvert] = useState(false);
  const convertButton = useRef<HTMLButtonElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>((location.state as { startError?: string } | null)?.startError ?? "");
  const [loadError, setLoadError] = useState("");
  useDocumentTitle(detail?.title ?? DRAFT_REVIEW_TITLE);
  useWorksheetActivity(detail !== null);

  const [loadedSelection, setLoadedSelection] = useState<typeof selection | null>(null);
  const pollFailed = useRef(false);
  const running = detail?.checks.some((check) => check.status === "running") ?? false;
  useEffect(() => {
    let live = true;
    pollFailed.current = false;
    api.draftReviews.get(reviewId, selection.version, selection.check).then((value) => {
      if (!live) return;
      setDetail(value);
      setLoadError("");
      setLoadedSelection(selection);
    }).catch((err: unknown) => {
      if (live) setLoadError(errorMessage(err));
    });
    return () => { live = false; };
  }, [reviewId, selection]);

  // Unsaved edits: kept while the editor is open (only when they differ from the saved blocks),
  // offered again when the same version of this review is opened later.
  const shownVersion = detail?.version_no;
  const shownBlocks = detail?.blocks;
  const isLatest = detail !== null && detail.versions[0]?.version_no === shownVersion;
  useEffect(() => {
    if (!edit || shownVersion === undefined || !shownBlocks) return;
    const changed = edit.length !== shownBlocks.length
      || edit.some((block, index) => block.text !== shownBlocks[index]?.text);
    const key = draftEditKey(reviewId, shownVersion);
    if (changed) writeJson(key, edit.map(({ text, from, page }) => ({ text, from, page })));
    else writeStored(key, null);
  }, [edit, reviewId, shownVersion, shownBlocks]);
  useEffect(() => {
    if (shownVersion === undefined || !shownBlocks || !isLatest || restoreChecked.current) return;
    restoreChecked.current = true;
    // A draft started on a version that has since been replaced no longer fits anything.
    removeStoredWithPrefix(`${DRAFT_EDIT_PREFIX}${reviewId}:`, draftEditKey(reviewId, shownVersion));
    const kept = storedEdit(reviewId, shownVersion);
    if (!kept) {
      writeStored(draftEditKey(reviewId, shownVersion), null);
      return;
    }
    setEdit(kept.map((block) => ({ ...block, key: nextKey.current++ })));
    setRestored(true);
  }, [reviewId, shownVersion, shownBlocks, isLatest]);
  useEffect(() => {
    if (keepSpotFor.current === null || shownVersion !== keepSpotFor.current) return;
    keepSpotFor.current = null;
    if (spot) {
      const head = itemHeads.current.get(spot);
      if (head) scrollToTarget(head);
    }
  }, [shownVersion, spot]);

  usePoll(running && loadedSelection === selection, async (signal) => {
    try {
      const value = await api.draftReviews.get(reviewId, selection.version, selection.check);
      if (signal.aborted) return;
      pollFailed.current = false;
      setLoadError("");
      setDetail(value);
    } catch (err) {
      if (signal.aborted) return;
      pollFailed.current = true;
      setLoadError(errorMessage(err));
    }
  }, () => pollFailed.current ? draftReviewConfig.retryMs : draftReviewConfig.pollMs, { scope: selection });

  if (!detail) {
    return (
      <div className="draft-review-page">
        <Link className="text-link is-plain" to="/draft-reviews">回初稿檢核</Link>
        {loadError ? (
          <>
            <ErrorText message={loadError} />
            <button type="button" className="text-link is-plain" onClick={() => setSelection({ ...selection })}>再試一次</button>
          </>
        ) : <Loading label="讀取初稿中…" />}
      </div>
    );
  }

  const current = detail;
  const version = current.version_no;
  const latest = current.versions[0]?.version_no === version;
  const checks = current.checks.filter((check) => check.version_no === version);
  const displayedCheck = current.check;
  /** A check of an earlier version, with its positions mapped onto this one. */
  const carried = displayedCheck !== null && displayedCheck.version_no !== version;
  const canDecide = latest && (carried
    ? displayedCheck.id === current.checks.find((check) => check.status === "done")?.id
    : displayedCheck?.id === checks[0]?.id);

  async function action(operation: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await operation();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  function startEditing(evidence?: DraftEvidence) {
    if (!latest || edit) return;
    afterEditOpens.current = evidence ? () => pointTo(evidence) : null;
    setEdit(current.blocks.map((block, index) => ({ ...block, from: index, key: nextKey.current++ })));
  }

  function pointTo(evidence: DraftEvidence) {
    const target = focus.current.get(evidence.block);
    if (!target) return;
    // A line that was edited since the check is no longer the one to mark.
    setHighlight(evidence.changed ? null : { block: evidence.block, line: evidence.line });
    target.focus({ preventScroll: true });
    scrollToTarget(target);
    if (target instanceof HTMLTextAreaElement) {
      const lines = target.value.split("\n");
      const start = lines.slice(0, evidence.line - 1).reduce((total, line) => total + line.length + 1, 0);
      target.setSelectionRange(start, start + (lines[evidence.line - 1]?.length ?? 0));
    }
  }

  function bringIntoView(target: HTMLElement | undefined) {
    if (!target) return;
    target.focus({ preventScroll: true });
    scrollToTarget(target);
  }

  function showItem(itemId: string) {
    setSpot(itemId);
    bringIntoView(itemHeads.current.get(itemId));
  }

  function showFix(fix: DraftFixAt) {
    setHighlight(null);
    const at = current.blocks.findIndex((_, index) => blockLetter(index) === fix.block);
    if (at < 0) return;
    if (fix.place === "in") {
      setPlace(`block:${fix.block}`);
      bringIntoView(focus.current.get(fix.block));
    } else {
      const gap = fix.place === "before" ? at : at + 1;
      setPlace(`insert:${gap}`);
      bringIntoView(markers.current.get(gap));
    }
  }

  /** 我會修改 on an item with a suggested place: edit that block, or a new empty block put there. */
  function editAt(fix: DraftFixAt) {
    if (!latest || edit) return;
    const blocks: LocalEdit[] = current.blocks.map((block, index) => ({ ...block, from: index, key: nextKey.current++ }));
    let at = blocks.findIndex((_, index) => blockLetter(index) === fix.block);
    if (at < 0) {
      startEditing();
      return;
    }
    if (fix.place !== "in" && blocks.length < MAX_BLOCKS) {
      if (fix.place === "after") at += 1;
      blocks.splice(at, 0, { text: "", from: null, page: null, key: nextKey.current++ });
    }
    afterEditOpens.current = () => bringIntoView(focus.current.get(blockLetter(at)));
    setEdit(blocks);
    setHighlight(null);
  }

  async function decide(decision: DraftDecision) {
    if (!displayedCheck) return;
    const saved = await api.draftReviews.decide(reviewId, displayedCheck.id, decision);
    setDetail((current) => current?.check?.id === displayedCheck.id ? {
      ...current,
      decisions: [...current.decisions.filter((item) => item.item_id !== saved.item_id), saved],
    } : current);
    if (decision.choice === "revise" && !edit) {
      const judged = displayedCheck.items.find((item) => item.id === decision.item_id);
      if (judged?.fix_at) editAt(judged.fix_at);
      // A carried check: a line that was edited or whose block is gone no longer says where to go.
      else startEditing(judged?.evidence.find((entry) => !entry.gone && !entry.changed));
    }
  }

  function closeEditor() {
    writeStored(draftEditKey(reviewId, version), null);
    setEdit(null);
    setRestored(false);
  }

  function selectVersion(next: number) {
    setError("");
    setHighlight(null);
    setSpot(null);
    setPlace(null);
    setSelection({ version: next });
  }

  const visibleBlocks = edit ?? current.blocks.map((block, index) => ({ ...block, key: index, from: index }));
  // The positions belong to the saved version the check read: hidden while it is being edited.
  const fixes = !edit && displayedCheck?.status === "done" ? placeFixes(current.blocks.length, displayedCheck.items) : null;
  const criterion = (itemId: string) => current.items.find((entry) => entry.id === itemId)?.name ?? "";
  const fixTags = (items: DraftCheckItem[]) => items.map((item) => (
    <li key={item.id}>
      <button type="button" className={`siop-rating is-${item.rating}`} onClick={() => showItem(item.id)}>
        {`${item.id} ${criterion(item.id)} · ${RATING_LABEL[item.rating]}`}
      </button>
    </li>
  ));
  const insertHint = (at: number) => {
    const items = fixes?.inserts.get(at);
    if (!items?.length) return null;
    const label = at < current.blocks.length
      ? `建議在區塊 ${blockLetter(at)} 前新增一塊`
      : `建議在區塊 ${blockLetter(at - 1)} 後新增一塊`;
    return (
      <div role="group" aria-label={label} tabIndex={-1}
        className={`draft-review-insert${place === `insert:${at}` ? " is-spot" : ""}`}
        ref={(node) => {
          if (node) markers.current.set(at, node);
          else markers.current.delete(at);
        }}>
        <span className="meta">建議在這裡新增一塊：</span>
        <ul className="draft-review-fix-tags">{fixTags(items)}</ul>
      </div>
    );
  };

  return (
    <div className="draft-review-page">
      <header>
        <Link className="text-link is-plain" to="/draft-reviews">回初稿檢核</Link>
        <h1>{current.title}</h1>
        <p>這是給你的建議，不是評分。</p>
        <p className="meta">課文：{current.passage_title || "貼上的課文"}</p>
      </header>
      <div className="button-row draft-review-toolbar">
        <label htmlFor={`${id}-version`}>初稿版本</label>
        <select id={`${id}-version`} value={version} disabled={busy || !!edit}
          onChange={(event) => selectVersion(Number(event.target.value))}>
          {current.versions.map((entry, i) => (
            <option key={entry.version_no} value={entry.version_no}>
              第 {entry.version_no} 版{i === 0 ? "（最新）" : ""} · {shortDateTime(entry.created_at)}
            </option>
          ))}
        </select>
        {current.source_material_id !== null && (
          <button ref={originalButton} className="text-link is-plain" type="button" onClick={() => setShowOriginal(true)}>查看上傳原檔</button>
        )}
      </div>
      {(loadError || error) && (
        <div>
          <ErrorText message={loadError || error} />
          {loadError && <button type="button" className="text-link is-plain" onClick={() => setSelection({ ...selection })}>重新載入初稿</button>}
        </div>
      )}
      <div className="draft-review-columns">
        <section className="draft-review-panel" aria-labelledby={`${id}-blocks`}>
          <div className="head-row draft-review-panel-head">
            <h2 id={`${id}-blocks`}>初稿內容</h2>
            {latest && !edit && <button className="text-link is-plain" type="button" disabled={busy}
              onClick={() => startEditing()}>編輯初稿</button>}
          </div>
          {current.notice && <p className="material-warning" role="note">{current.notice}</p>}
          {edit && <p className="field-hint">儲存後會新增一版，原稿可從上方版本選單查看。</p>}
          {edit && restored && (
            <p className="field-hint" role="status">
              已還原上次還沒儲存的修改。{" "}
              <button type="button" className="text-link is-plain" disabled={busy} onClick={closeEditor}>捨棄</button>
            </p>
          )}
          {fixes && (fixes.inBlock.size > 0 || fixes.inserts.size > 0) && (
            <p className="field-hint">標籤是 SIOP 檢核建議修改或新增內容的位置，點標籤可以看那一項。</p>
          )}
          <ol className="draft-review-blocks">
            {visibleBlocks.map((block, index) => {
              const letter = blockLetter(index);
              const lines = highlight?.block === letter ? block.text.split("\n") : null;
              const highlightedLine = (highlight?.line ?? 1) - 1;
              const target = (node: HTMLElement | null) => {
                if (node) focus.current.set(letter, node);
                else focus.current.delete(letter);
              };
              const tags = fixes?.inBlock.get(letter);
              return (
                <li key={block.key} className={!edit && place === `block:${letter}` ? "is-spot" : undefined}>
                  {insertHint(index)}
                  <div className="head-row">
                    <h3 ref={edit ? undefined : target} tabIndex={edit ? undefined : -1}
                      id={`${id}-block-${letter}`}>區塊 {letter}</h3>
                    {block.page !== null && <span className="meta">原檔第 {block.page} 頁</span>}
                    {edit && <button type="button" className="text-link is-plain" disabled={busy || edit.length === 1}
                      aria-label={`移除區塊 ${letter}`}
                      onClick={() => setEdit(edit.filter((entry) => entry.key !== block.key))}>移除</button>}
                  </div>
                  {tags && (
                    <div className="draft-review-fix-row">
                      <span className="meta">建議在這一塊修改：</span>
                      <ul className="draft-review-fix-tags" aria-label={`建議改在區塊 ${letter} 的項目`}>{fixTags(tags)}</ul>
                    </div>
                  )}
                  {edit ? (
                    <textarea ref={target} aria-labelledby={`${id}-block-${letter}`} rows={5}
                      maxLength={4000} disabled={busy} value={block.text}
                      onChange={(event) => {
                        const text = event.target.value;
                        setEdit(edit.map((entry) => entry.key === block.key ? { ...entry, text } : entry));
                      }} />
                  ) : (
                    <p className="draft-review-block-text">{lines ? (
                      <>
                        {lines.slice(0, highlightedLine).join("\n")}{highlightedLine > 0 && "\n"}
                        <mark>{lines[highlightedLine]}</mark>
                        {highlightedLine < lines.length - 1 && "\n"}{lines.slice(highlightedLine + 1).join("\n")}
                      </>
                    ) : block.text}</p>
                  )}
                </li>
              );
            })}
          </ol>
          {insertHint(current.blocks.length)}
          {edit && (
            <div className="button-row draft-review-edit-actions">
              <button type="button" className="primary-button" disabled={busy || edit.some((block) => !block.text.trim())}
                onClick={() => void action(async () => {
                  const saved = await api.draftReviews.save(reviewId, version, edit.map(({ text, from }) => ({ text, from })));
                  writeStored(draftEditKey(reviewId, version), null);
                  setEdit(null);
                  setRestored(false);
                  setHighlight(null);
                  // The letters belong to the version just left: a block inserted above shifts them.
                  setPlace(null);
                  keepSpotFor.current = saved.version_no;
                  setSelection({ version: saved.version_no });
                })}>儲存新版本</button>
              <button type="button" className="tool-button" disabled={busy || edit.length >= MAX_BLOCKS}
                onClick={() => setEdit([...edit, { text: "", from: null, page: null, key: nextKey.current++ }])}>新增區塊</button>
              <button type="button" className="text-link is-plain" disabled={busy} onClick={closeEditor}>取消編輯</button>
            </div>
          )}
          <div className="draft-review-convert">
            {current.worksheet_id !== null ? (
              <Link className="text-link" to={`/worksheets/${current.worksheet_id}`}>開啟已轉入的學習單</Link>
            ) : latest && !edit && (
              <button ref={convertButton} type="button" className="text-link is-plain" disabled={busy}
                onClick={() => setShowConvert(true)}>想請 Manna 幫我改</button>
            )}
          </div>
        </section>
        <section className="draft-review-panel" aria-labelledby={`${id}-checks`}>
          <div className="head-row draft-review-panel-head">
            <h2 id={`${id}-checks`}>SIOP 檢核</h2>
            {latest && (
              <button type="button" className="primary-button" disabled={busy || running || !!edit}
                onClick={() => void action(async () => {
                  const check = await api.draftReviews.check(reviewId, version);
                  setSelection({ version, check: check.id });
                })}>
                {current.checks.length ? "重新檢核" : "開始檢核"}
              </button>
            )}
          </div>
          {checks.length > 1 && (
            <div className="draft-review-field">
              <label className="field-label" htmlFor={`${id}-check`}>檢核紀錄</label>
              <select id={`${id}-check`} value={displayedCheck?.id ?? ""} disabled={busy || !!edit}
                onChange={(event) => setSelection({ version, check: Number(event.target.value) })}>
                {checks.map((check, i) => (
                  <option key={check.id} value={check.id}>第 {checks.length - i} 次 · {shortDateTime(check.created_at)}</option>
                ))}
              </select>
            </div>
          )}
          {displayedCheck?.status === "running" && <Loading label="Manna 正在檢核初稿…" />}
          {displayedCheck?.status === "failed" && <ErrorText message={displayedCheck.error} />}
          {!displayedCheck && <p className="field-hint">這個版本還沒有檢核結果。</p>}
          {displayedCheck?.status === "done" && (
            <>
              {carried && (
                <p className="field-hint">
                  {latest
                    ? `這是第 ${displayedCheck.version_no} 版的檢核結果。初稿已經改到第 ${version} 版，全部改完後可以按「重新檢核」。`
                    : `這是第 ${displayedCheck.version_no} 版的檢核結果，第 ${version} 版沒有自己的檢核。`}
                </p>
              )}
              {displayedCheck.core_used &&
                <p className="field-hint">已用單元 CoRe 對照項目 1–2、23–24、30。</p>}
              {edit && <p className="field-hint">下列依據來自已儲存的第 {version} 版。</p>}
              <ul className="draft-review-results" key={displayedCheck.id}>
                {current.items.map((item) => {
                  const judgment = displayedCheck.items.find((result) => result.id === item.id);
                  const previous = current.decisions.find((decision) => decision.item_id === item.id);
                  return (
                    <li key={item.id} className={spot === item.id ? "is-spot" : undefined}>
                      <div className="head-row">
                        <h3 tabIndex={-1} ref={(node) => {
                          if (node) itemHeads.current.set(item.id, node);
                          else itemHeads.current.delete(item.id);
                        }}>{item.id}　{item.name}</h3>
                        <span className={`siop-rating ${judgment ? `is-${judgment.rating}` : "is-none"}`}>
                          {judgment ? RATING_LABEL[judgment.rating] : "AI 不評"}
                        </span>
                      </div>
                      {item.scope === "classroom" ? <p className="field-hint">{item.note}</p> : judgment && (
                        <>
                          <p className="field-hint">{item.question}</p>
                          {item.scope === "partial" && <p className="meta">{item.note}</p>}
                          {judgment.evidence.length ? (
                            <ul className="draft-review-evidence">
                              {judgment.evidence.map((evidence, index) => (
                                <li key={`${index}:${evidence.block}:${evidence.line}`}>
                                  {evidence.gone ? (
                                    <span className="meta">原本的區塊已經移除</span>
                                  ) : (
                                    <>
                                      <button type="button" className="text-link is-plain" disabled={!!edit}
                                        onClick={() => pointTo(evidence)}>
                                        區塊 {evidence.block} · 第 {evidence.line} 行{evidence.page !== null && `（原檔第 ${evidence.page} 頁）`}
                                      </button>
                                      {evidence.changed && <span className="meta">這一行已經改過</span>}
                                    </>
                                  )}
                                  <blockquote>{evidence.quote}</blockquote>
                                </li>
                              ))}
                            </ul>
                          ) : <p>初稿全文未見這項的書面依據。</p>}
                          {judgment.gap && <p>書面依據仍缺少「{judgment.gap}」。</p>}
                          {judgment.fix_at && (
                            <p>
                              <button type="button" className="text-link is-plain" disabled={!!edit}
                                onClick={() => judgment.fix_at && showFix(judgment.fix_at)}>
                                {fixLabel(judgment.fix_at)}
                              </button>
                            </p>
                          )}
                          {judgment.rating !== "met" && canDecide ? (
                            <ItemDecisions item={item.id} previous={previous} label={item.name} onSave={decide} />
                          ) : previous && <p className="meta">已記錄：{DECISIONS[previous.choice]}{previous.reason && `（${previous.reason}）`}</p>}
                        </>
                      )}
                    </li>
                  );
                })}
              </ul>
            </>
          )}
        </section>
      </div>
      {showOriginal && current.source_material_id !== null && (
        <Dialog title="上傳的初稿原檔" returnFocus={() => originalButton.current} onClose={() => setShowOriginal(false)}>
          <MaterialContent materialId={current.source_material_id} annotate={false} />
        </Dialog>
      )}
      {showConvert && (
        <Dialog title="到學習單使用「改這一區」" returnFocus={() => convertButton.current}
          onClose={() => { if (!busy) setShowConvert(false); }}>
          <p>把第 {version} 版的區塊帶到學習單後，找到要改的區塊，再按「改這一區」提出你的要求。</p>
          <ErrorText message={error} />
          <div className="button-row">
            <button type="button" className="primary-button" disabled={busy} onClick={() => void action(async () => {
              const result = await api.draftReviews.convert(reviewId, version);
              navigate(`/worksheets/${result.worksheet_id}`);
            })}>{busy ? "轉入中…" : "轉入學習單"}</button>
          </div>
        </Dialog>
      )}
    </div>
  );
}

export function DraftReviewPage() {
  const reviewId = Number(useParams().reviewId);
  return <Review key={reviewId} reviewId={reviewId} />;
}
