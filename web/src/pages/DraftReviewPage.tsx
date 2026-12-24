import { shortDateTime } from "../lib/time";
import { useCallback,useEffect,useId,useRef,useState } from "react";
import { Link,useLocation,useNavigate,useParams } from "react-router";
import { api,errorMessage } from "../api/client";
import {
  type DraftBlockEdit,type DraftCheckItem,type DraftDecision,type DraftEvidence,type DraftFixAt,
  type DraftReview,type DraftSummary,
} from "../api/types";
import { Dialog } from "../components/Dialog";
import { CheckResults,blockLetter } from "../components/draftReview/CheckResults";
import { OncePerPage } from "../components/OncePerPage";
import { ExamReferences } from "../components/material/ExamReferences";
import { MaterialViewer } from "../components/material/MaterialViewer";
import { ErrorText, LoadError, Loading } from "../components/common";
import { OriginalFile } from "../components/draftReview/OriginalFile";
import {
  DRAFT_REVIEW_TITLE,
} from "../lib/draftReview";
import { RATING_LABEL } from "../lib/prep";
import { startLink } from "../lib/start";
import { useMediaQuery } from "../lib/useMediaQuery";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useWorksheetActivity } from "../lib/useWorksheetActivity";
import { draftEditKey,DRAFT_EDIT_PREFIX,readJson,removeStoredWithPrefix,writeJson,writeStored } from "../lib/storage";
import { usePoll } from "../lib/usePoll";

/** The list of past reviews (/draft-reviews): the questions are asked in the home page's chat window. */
export function DraftReviewOpenPage() {
  useDocumentTitle("我的初稿檢核");
  const [history, setHistory] = useState<DraftSummary[] | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let current = true;
    void api.draftReviews.list().then((value) => current && setHistory(value))
      .catch((err: unknown) => current && setError(errorMessage(err)));
    return () => { current = false; };
  }, []);

  return (
    <OncePerPage>
      <div className="draft-review-page draft-review-open-page">
        <header>
          <Link className="text-link is-plain" to="/">回首頁</Link>
          <h1>我的初稿檢核</h1>
        </header>
        <div className="button-row">
          <Link className="primary-button" {...startLink("review")}>檢核新的初稿</Link>
        </div>
        <ErrorText message={error} />
        {history === null ? null : history.length === 0 ? (
          <p className="quiet-note">還沒有檢核過的初稿。</p>
        ) : (
          <ul className="rows is-compact">
            {history.map((entry) => (
              <li className="row" key={entry.id}>
                <Link className="draft-review-history-title" to={`/draft-reviews/${entry.id}`}>{entry.title}</Link>
                <div className="draft-review-history-meta meta">
                  <time dateTime={entry.created_at}>{shortDateTime(entry.created_at)}</time>
                  {entry.worksheet_id != null && (
                    <span className="draft-review-converted">
                      <span>已轉入學習單</span>
                      <Link className="text-link" to={`/worksheets/${entry.worksheet_id}`}>開啟學習單</Link>
                    </span>
                  )}
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </OncePerPage>
  );
}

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

type LocalEdit = DraftBlockEdit & { key: number; page: number | null; forItem?: string };
type ConvertMode = { kind: "complete" } | { kind: "manna"; itemId?: string };

export const draftReviewConfig = { pollMs: 1500, retryMs: 3000 };

function Review({ reviewId }: { reviewId: number }) {
  const location = useLocation();
  const navigate = useNavigate();
  const id = useId();
  const narrow = useMediaQuery("(max-width: 50rem)");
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
  /** The exam reference being read beside the draft (#676). */
  const [referenceId, setReferenceId] = useState<number | null>(null);
  const closeReference = useCallback(() => setReferenceId(null), []);
  const [convertMode, setConvertMode] = useState<ConvertMode | null>(null);
  const convertTrigger = useRef<HTMLElement | null>(null);
  const returnToConvertTrigger = useCallback(() => convertTrigger.current, []);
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
    const touched = edit.filter((block) => !block.forItem || block.text.trim());
    const changed = touched.length !== shownBlocks.length
      || touched.some((block, index) => block.from !== index || block.text !== shownBlocks[index]?.text);
    const key = draftEditKey(reviewId, shownVersion);
    if (changed) writeJson(key, touched.map(({ text, from, page }) => ({ text, from, page })));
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
          <LoadError message={loadError} retry={() => setSelection({ ...selection })} />
        ) : <Loading label="讀取初稿中…" />}
      </div>
    );
  }

  const current = detail;
  const version = current.version_no;
  const latest = current.versions[0]?.version_no === version;
  const references = current.material_exam?.references;
  const reference = references?.find((r) => r.id === referenceId);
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

  function startEditing(evidence?: DraftEvidence, focusAfterOpen = false) {
    if (!latest || edit) return;
    afterEditOpens.current = evidence ? () => pointTo(evidence)
      : focusAfterOpen ? () => bringIntoView(focus.current.get("A")) : null;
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
  function editAt(fix: DraftFixAt, focusAfterOpen: boolean, itemId: string) {
    if (!latest || edit) return;
    const blocks: LocalEdit[] = current.blocks.map((block, index) => ({ ...block, from: index, key: nextKey.current++ }));
    let at = blocks.findIndex((_, index) => blockLetter(index) === fix.block);
    if (at < 0) {
      startEditing(undefined, focusAfterOpen);
      return;
    }
    if (fix.place !== "in" && blocks.length < MAX_BLOCKS) {
      if (fix.place === "after") at += 1;
      blocks.splice(at, 0, { text: "", from: null, page: null, key: nextKey.current++, forItem: itemId });
    }
    afterEditOpens.current = focusAfterOpen ? () => bringIntoView(focus.current.get(blockLetter(at))) : null;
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
    if (decision.choice === "revise") setSpot(decision.item_id);
    if (decision.choice === "revise" && !edit) editFor(decision.item_id, !narrow);
  }

  function editFor(itemId: string, focusAfterOpen: boolean) {
    const judged = displayedCheck?.items.find((item) => item.id === itemId);
    const evidence = judged?.evidence.find((entry) => !entry.gone && !entry.changed);
    if (!edit) {
      if (judged?.fix_at) editAt(judged.fix_at, focusAfterOpen, itemId);
      // A carried check may have lost its place and evidence to subsequent edits.
      else startEditing(focusAfterOpen ? evidence : undefined, focusAfterOpen);
      return;
    }
    const letter = judged?.fix_at?.block ?? evidence?.block;
    const from = current.blocks.findIndex((_, index) => blockLetter(index) === letter);
    const draftBlock = edit.find((block) => block.forItem === itemId) ?? edit.find((block) => block.from === from);
    const at = draftBlock ? edit.indexOf(draftBlock) : 0;
    bringIntoView(focus.current.get(blockLetter(at)));
  }

  function closeEditor() {
    writeStored(draftEditKey(reviewId, version), null);
    setEdit(null);
    setRestored(false);
  }

  async function saveBlocks(blocks: LocalEdit[]) {
    const saved = await api.draftReviews.save(reviewId, version, blocks.map(({ text, from }) => ({ text, from })));
    closeEditor();
    setHighlight(null);
    // The letters belong to the version just left: a block inserted above shifts them.
    setPlace(null);
    keepSpotFor.current = saved.version_no;
    setSelection({ version: saved.version_no });
    return saved.version_no;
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
  const existing = current.latest_conversion ?? (current.worksheet_id === null
    ? null
    : { worksheet_id: current.worksheet_id, version_no: version });
  const pendingBlocks = (edit ?? []).filter((block) => !block.forItem || block.text.trim());
  const hasUnsavedChanges = edit !== null && (pendingBlocks.length !== current.blocks.length
    || pendingBlocks.some((block, index) => block.from !== index || block.text !== current.blocks[index]?.text));
  const needsNewWorksheet = hasUnsavedChanges || current.worksheet_id === null;
  const invalidBlocks = hasUnsavedChanges && (!pendingBlocks.length || pendingBlocks.some((block) => !block.text.trim()));
  const mannaItem = convertMode?.kind === "manna"
    ? displayedCheck?.items.find((item) => item.id === convertMode.itemId)
    : undefined;
  const mannaFix = mannaItem?.fix_at?.place === "in" ? mannaItem.fix_at : null;

  function openWorksheet(worksheetId: number, sourceVersion: number, savedEdits = false) {
    const originalIndex = mannaFix ? current.blocks.findIndex((_, index) => blockLetter(index) === mannaFix.block) : -1;
    const at = !mannaFix || originalIndex === -1 ? -1
      : savedEdits ? pendingBlocks.findIndex((block) => block.from === originalIndex)
      : sourceVersion === version ? originalIndex : -1;
    navigate(`/worksheets/${worksheetId}`, at < 0 ? undefined : { state: { draftBlock: `b${at + 1}` } });
  }

  async function convertLatest() {
    const sourceVersion = hasUnsavedChanges ? await saveBlocks(pendingBlocks) : version;
    const result = await api.draftReviews.convert(reviewId, sourceVersion);
    openWorksheet(result.worksheet_id, result.version_no ?? sourceVersion, hasUnsavedChanges);
  }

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
        <p className="meta">
          課文：{current.passage_title || "貼上的課文"}
          {current.material_exam?.section && `｜${current.material_exam.section}`}
        </p>
        <ExamReferences
          references={references}
          open={reference?.id ?? null}
          onToggle={(materialId) => setReferenceId(referenceId === materialId ? null : materialId)}
        />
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
        <div className="draft-review-frame">
        <section className="draft-review-panel" aria-labelledby={`${id}-blocks`}>
          <div className="head-row draft-review-panel-head">
            <h2 id={`${id}-blocks`}>初稿內容</h2>
            {latest && <div className="button-row">
              {!edit && <button className="text-link is-plain" type="button" disabled={busy}
                onClick={() => startEditing()}>編輯初稿</button>}
              <button className="text-link is-plain" type="button" disabled={busy || loadedSelection !== selection}
                onClick={(event) => { convertTrigger.current = event.currentTarget; setError(""); setConvertMode({ kind: "manna" }); }}>
                想請 Manna 幫我改
              </button>
            </div>}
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
                onClick={() => void action(async () => { await saveBlocks(edit); })}>儲存新版本</button>
              <button type="button" className="tool-button" disabled={busy || edit.length >= MAX_BLOCKS}
                onClick={() => setEdit([...edit, { text: "", from: null, page: null, key: nextKey.current++ }])}>新增區塊</button>
              <button type="button" className="text-link is-plain" disabled={busy} onClick={closeEditor}>取消編輯</button>
            </div>
          )}
        </section>
        </div>
        <div className="draft-review-frame">
        <section className="draft-review-panel" aria-labelledby={`${id}-checks`}>
          <div className="head-row draft-review-panel-head">
            <h2 id={`${id}-checks`}>SIOP 檢核</h2>
            {latest ? (
              <div className="button-row">
                <button type="button" className="secondary-button" disabled={busy || running || !!edit}
                  onClick={() => void action(async () => {
                    const check = await api.draftReviews.check(reviewId, version);
                    setSelection({ version, check: check.id });
                  })}>
                  {current.checks.length ? "重新檢核" : "開始檢核"}
                </button>
                <button type="button" className="primary-button" disabled={busy || loadedSelection !== selection}
                  onClick={(event) => { convertTrigger.current = event.currentTarget; setError(""); setConvertMode({ kind: "complete" }); }}>
                  完成，轉成學習單
                </button>
              </div>
            ) : current.worksheet_id !== null && (
              <Link className="text-link" to={`/worksheets/${current.worksheet_id}`}>開啟第 {version} 版轉成的學習單</Link>
            )}
          </div>
          {latest && existing && <p className="meta">已用第 {existing.version_no} 版轉成學習單。</p>}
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
              <CheckResults detail={current} check={displayedCheck} canDecide={canDecide} disabled={!!edit} spot={spot}
                headRef={(itemId, node) => {
                  if (node) itemHeads.current.set(itemId, node);
                  else itemHeads.current.delete(itemId);
                }}
                onDecide={decide} onEvidence={pointTo} onFix={showFix}
                onManualEdit={narrow ? (itemId) => editFor(itemId, true) : undefined}
                onManna={(itemId, trigger) => { convertTrigger.current = trigger; setError(""); setConvertMode({ kind: "manna", itemId }); }} />
            </>
          )}
        </section>
        </div>
      </div>
      {reference && (
        <MaterialViewer mode="panel" materialId={reference.id} open onClose={closeReference}
          heading={reference.label} closeLabel="關閉" />
      )}
      {showOriginal && current.source_material_id !== null && (
        <Dialog title="上傳的初稿原檔" size="large" returnFocus={() => originalButton.current} onClose={() => setShowOriginal(false)}>
          <OriginalFile materialId={current.source_material_id} />
        </Dialog>
      )}
      {convertMode && (
        <Dialog title={convertMode.kind === "manna" ? "到學習單使用「改這一區」" : "完成，轉成學習單"}
          busy={busy} returnFocus={returnToConvertTrigger} onClose={() => setConvertMode(null)}>
          {mannaItem && <p>正在處理 SIOP 項目 {mannaItem.id}「{criterion(mannaItem.id)}」。開啟學習單後，可以在要改的區塊按「改這一區」。</p>}
          {convertMode.kind === "manna" && !mannaItem && <p>開啟學習單後，可以在要改的區塊按「改這一區」。</p>}
          {existing && <p>已用第 {existing.version_no} 版轉成學習單。</p>}
          {hasUnsavedChanges ? (
            <p>先把目前的修改存成新版本，再用新版本轉成學習單。</p>
          ) : needsNewWorksheet && <p>將用第 {version} 版轉成學習單。</p>}
          {existing && needsNewWorksheet && <p>新版會另存成一份學習單，保留先前學習單的編輯。</p>}
          {invalidBlocks && <p className="field-hint">請先填寫或移除空白區塊，再轉成學習單。</p>}
          <ErrorText message={error} />
          <div className="button-row">
            {needsNewWorksheet && (
              <button type="button" className="primary-button" disabled={busy || invalidBlocks}
                onClick={() => void action(convertLatest)}>
                {busy ? "處理中…" : hasUnsavedChanges ? "儲存並轉成學習單" : existing ? "用最新版另建學習單" : "轉成學習單"}
              </button>
            )}
            {existing && (
              <button type="button" className={needsNewWorksheet ? "secondary-button" : "primary-button"} disabled={busy}
                onClick={() => openWorksheet(existing.worksheet_id, existing.version_no)}>
                {needsNewWorksheet ? `保留並開啟第 ${existing.version_no} 版的學習單` : "開啟這份學習單"}
              </button>
            )}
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
