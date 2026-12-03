import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { DraftDecision, DraftReview, WorksheetContent, WorksheetDraftReview } from "../../api/types";
import { projectSheet } from "../../lib/worksheet";
import { usePoll } from "../../lib/usePoll";
import { ErrorText, Loading } from "../common";
import { CheckResults, letterIndex, type DoneDraftCheck, type PlaceOnSheet } from "./CheckResults";

export const draftCheckSideConfig = { pollMs: 1500, retryMs: 3000 };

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

/**
 * The worksheet's blocks by id, lettered as the editor first shows them (the student version of
 * the first level). After the teacher adds, removes or moves blocks these letters no longer match
 * the draft's: `b3` was the draft's C and may now print as D.
 */
export function sheetBlockNames(content: WorksheetContent): ReadonlyMap<string, SheetBlockName> {
  const sheet = projectSheet(content, content.levels[0] ?? "standard", "student");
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
 * The check the panel shows: the newest one of the latest version (as the review page opens), or,
 * while that one runs or after it failed, the newest finished check, so the results the teacher
 * was working through stay. `newer` is then the check that has not finished.
 */
interface Shown {
  detail: DraftReview;
  newer: "running" | "failed" | null;
}

async function loadShown(reviewId: number): Promise<Shown> {
  const latest = await api.draftReviews.get(reviewId);
  const check = latest.check;
  if (!check || check.status === "done") return { detail: latest, newer: null };
  const done = latest.checks.find((entry) => entry.status === "done");
  if (!done) return { detail: latest, newer: null };
  // The API pairs a chosen check with its own version: its places are that version's blocks.
  const detail = await api.draftReviews.get(reviewId, done.version_no, done.id);
  return { detail, newer: check.status === "running" ? "running" : "failed" };
}

/**
 * The SIOP check of the draft a worksheet was made from, shown beside the worksheet while the
 * teacher edits it (issue: the check was only on the review page, one page away from the work).
 * Loads the newest version of the review (its check may be one carried over from an earlier
 * version), lists every item as the review page does, and records 我會修改／保留原設計／不適用 with
 * the same API.
 *
 * The draft's blocks A, B, … became the worksheet's blocks `b1`, `b2`, … when it was converted, so
 * a place named in the check ("區塊 C") points at `b3` while that block is still in the worksheet.
 * The worksheet letters its blocks afresh, so when `b3` now prints as D the place says both
 * (「區塊 C（學習單 D 區）」), and when `b3` is gone it says so. Only the version that was converted
 * lines up like that: when the draft has been edited since, the places are only named.
 */
export function DraftCheckSide({
  source,
  blocks,
  onShowBlock,
}: {
  source: WorksheetDraftReview;
  /** The worksheet's blocks as they are now ([`sheetBlockNames`]). */
  blocks: ReadonlyMap<string, SheetBlockName>;
  /** Brings a worksheet block into view and lights it. */
  onShowBlock: (blockId: string) => void;
}) {
  const reviewId = source.review_id;
  const [shown, setShown] = useState<Shown | null>(null);
  const [loadError, setLoadError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const failed = useRef(false);

  useEffect(() => {
    let live = true;
    failed.current = false;
    loadShown(reviewId).then((value) => {
      if (!live) return;
      setShown(value);
      setLoadError("");
    }).catch((err: unknown) => {
      if (live) setLoadError(errorMessage(err));
    });
    return () => { live = false; };
  }, [reviewId, attempt]);

  const running = shown?.newer === "running" || shown?.detail.check?.status === "running";
  usePoll(running, async (signal) => {
    try {
      const value = await loadShown(reviewId);
      if (signal.aborted) return;
      failed.current = false;
      setLoadError("");
      setShown(value);
    } catch (err) {
      if (signal.aborted) return;
      failed.current = true;
      setLoadError(errorMessage(err));
    }
  }, () => failed.current ? draftCheckSideConfig.retryMs : draftCheckSideConfig.pollMs, { scope: reviewId });

  const backLink = <Link className="text-link" to={`/draft-reviews/${reviewId}`}>回到初稿檢核</Link>;
  const back = <p className="draft-check-side-back">{backLink}</p>;

  if (!shown) {
    return (
      <div className="draft-check-side">
        {loadError ? (
          <>
            <ErrorText message={loadError} />
            <button type="button" className="text-link is-plain" onClick={() => setAttempt((n) => n + 1)}>再試一次</button>
          </>
        ) : <Loading label="讀取 SIOP 檢核中…" />}
        {back}
      </div>
    );
  }

  const { detail, newer } = shown;
  const check = detail.check;
  const done: DoneDraftCheck | null = check?.status === "done" ? check : null;
  /** The version the places of the check are on (an older one when a newer check did not finish). */
  const version = detail.version_no;
  const latestVersion = detail.versions[0]?.version_no ?? version;
  const carried = check !== null && check.version_no !== version;
  const sameVersion = version === source.version_no;
  const checks = detail.checks.filter((entry) => entry.version_no === version);
  // As on the review page: only the newest check of the latest version takes decisions, so the
  // earlier results shown while a newer check runs or after it failed are read-only.
  const canDecide = done !== null && newer === null && (carried
    ? done.id === detail.checks.find((entry) => entry.status === "done")?.id
    : done.id === checks[0]?.id);

  /** Where the draft's block `letter` is on the worksheet now (see the component's comment). */
  const placeOf = (letter: string): { blockId: string | null; note: string | null } => {
    const at = letterIndex(letter);
    if (!sameVersion || at < 0) return { blockId: null, note: null };
    const id = `b${at + 1}`;
    const block = blocks.get(id);
    if (!block) return { blockId: null, note: "學習單裡已經沒有這一區" };
    const onSheet = `學習單${block.label ? " " : ""}${block.name}`;
    if (block.off) return { blockId: null, note: `${onSheet}，已關掉` };
    return { blockId: id, note: block.label === letter ? null : onSheet };
  };
  const place = (letter: string): PlaceOnSheet => {
    const found = placeOf(letter);
    return { note: found.note, linked: found.blockId !== null };
  };
  const show = (letter: string) => {
    const { blockId } = placeOf(letter);
    if (blockId) onShowBlock(blockId);
  };

  async function decide(decision: DraftDecision) {
    if (!done) return;
    const saved = await api.draftReviews.decide(reviewId, done.id, decision);
    setShown((now) => now?.detail.check?.id === done.id ? {
      ...now,
      detail: {
        ...now.detail,
        decisions: [...now.detail.decisions.filter((entry) => entry.item_id !== saved.item_id), saved],
      },
    } : now);
    if (decision.choice === "revise") {
      const fix = done.items.find((entry) => entry.id === decision.item_id)?.fix_at;
      if (fix) show(fix.block);
    }
  }

  return (
    <div className="draft-check-side">
      {back}
      <p className="meta">「{detail.title}」初稿第 {latestVersion} 版</p>
      <ErrorText message={loadError} />
      {newer && done && (
        <p className="field-hint" role="status">
          {newer === "running"
            ? "較新的一次檢核還在進行，這裡先顯示上一次完成的結果。"
            : "較新的一次檢核沒有完成，這裡先顯示上一次完成的結果。"}
          {backLink}
        </p>
      )}
      {!sameVersion && (
        <p className="field-hint">
          {version > source.version_no
            ? `這份學習單是用初稿第 ${source.version_no} 版轉入的，初稿後來又改到第 ${version} 版，區塊對不上了，所以這裡只標出位置，不連到學習單的區塊。`
            : `這裡的檢核結果是初稿第 ${version} 版的，這份學習單是用第 ${source.version_no} 版轉入的，區塊對不上，所以這裡只標出位置，不連到學習單的區塊。`}
        </p>
      )}
      {check?.status === "running" && <Loading label="Manna 正在檢核初稿…" />}
      {check?.status === "failed" && <ErrorText message={check.error} />}
      {!check && <p className="field-hint">這份初稿還沒有檢核結果，可以回到初稿檢核按「開始檢核」。</p>}
      {done && (
        <>
          {done.version_no !== latestVersion && (
            <p className="field-hint">這是第 {done.version_no} 版的檢核結果，初稿已經改到第 {latestVersion} 版。</p>
          )}
          {done.core_used && <p className="field-hint">已用單元 CoRe 對照項目 1–2、23–24、30。</p>}
          {sameVersion && blocks.size > 0 && (
            <p className="field-hint">點「建議改在區塊 X」，會跳到學習單裡對應的區塊。</p>
          )}
          <CheckResults detail={detail} check={done} canDecide={canDecide} onDecide={decide} place={place}
            onEvidence={(evidence) => show(evidence.block)}
            onFix={(fix) => show(fix.block)} />
        </>
      )}
    </div>
  );
}
