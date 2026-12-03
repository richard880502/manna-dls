import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { DraftDecision, DraftReview, WorksheetDraftReview } from "../../api/types";
import { usePoll } from "../../lib/usePoll";
import { ErrorText, Loading } from "../common";
import { CheckResults, letterIndex, type DoneDraftCheck } from "./CheckResults";

export const draftCheckSideConfig = { pollMs: 1500, retryMs: 3000 };

/**
 * The SIOP check of the draft a worksheet was made from, shown beside the worksheet while the
 * teacher edits it (issue: the check was only on the review page, one page away from the work).
 * Loads the newest version of the review (its check may be one carried over from an earlier
 * version), lists every item as the review page does, and records 我會修改／保留原設計／不適用 with
 * the same API.
 *
 * The draft's blocks A, B, … became the worksheet's blocks `b1`, `b2`, … when it was converted, so
 * a place named in the check ("區塊 C") points at `b3` while that block is still in the worksheet.
 * Only the version that was converted lines up like that: when the draft has been edited since,
 * the places are only named.
 */
export function DraftCheckSide({
  source,
  blockIds,
  onShowBlock,
}: {
  source: WorksheetDraftReview;
  /** The ids of the worksheet's blocks as they are now. */
  blockIds: readonly string[];
  /** Brings a worksheet block into view and lights it. */
  onShowBlock: (blockId: string) => void;
}) {
  const reviewId = source.review_id;
  const [detail, setDetail] = useState<DraftReview | null>(null);
  const [loadError, setLoadError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const failed = useRef(false);

  useEffect(() => {
    let live = true;
    failed.current = false;
    api.draftReviews.get(reviewId).then((value) => {
      if (!live) return;
      setDetail(value);
      setLoadError("");
    }).catch((err: unknown) => {
      if (live) setLoadError(errorMessage(err));
    });
    return () => { live = false; };
  }, [reviewId, attempt]);

  const running = detail?.check?.status === "running";
  usePoll(running, async (signal) => {
    try {
      const value = await api.draftReviews.get(reviewId);
      if (signal.aborted) return;
      failed.current = false;
      setLoadError("");
      setDetail(value);
    } catch (err) {
      if (signal.aborted) return;
      failed.current = true;
      setLoadError(errorMessage(err));
    }
  }, () => failed.current ? draftCheckSideConfig.retryMs : draftCheckSideConfig.pollMs, { scope: reviewId });

  const back = (
    <p className="draft-check-side-back">
      <Link className="text-link" to={`/draft-reviews/${reviewId}`}>回到初稿檢核</Link>
    </p>
  );

  if (!detail) {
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

  const check = detail.check;
  const done: DoneDraftCheck | null = check?.status === "done" ? check : null;
  const version = detail.version_no;
  const carried = check !== null && check.version_no !== version;
  const sameVersion = version === source.version_no;
  const checks = detail.checks.filter((entry) => entry.version_no === version);
  const canDecide = done !== null && (carried
    ? done.id === detail.checks.find((entry) => entry.status === "done")?.id
    : done.id === checks[0]?.id);

  /** The worksheet block that draft block `letter` became, when it is still there. */
  const blockFor = (letter: string) => {
    const at = letterIndex(letter);
    const id = at >= 0 ? `b${at + 1}` : "";
    return sameVersion && blockIds.includes(id) ? id : null;
  };

  async function decide(decision: DraftDecision) {
    if (!done) return;
    const saved = await api.draftReviews.decide(reviewId, done.id, decision);
    setDetail((now) => now?.check?.id === done.id ? {
      ...now,
      decisions: [...now.decisions.filter((entry) => entry.item_id !== saved.item_id), saved],
    } : now);
    if (decision.choice === "revise") {
      const fix = done.items.find((entry) => entry.id === decision.item_id)?.fix_at;
      const target = fix ? blockFor(fix.block) : null;
      if (target) onShowBlock(target);
    }
  }

  return (
    <div className="draft-check-side">
      {back}
      <p className="meta">「{detail.title}」初稿第 {version} 版</p>
      <ErrorText message={loadError} />
      {!sameVersion && (
        <p className="field-hint">
          這份學習單是用初稿第 {source.version_no} 版轉入的，初稿後來又改到第 {version} 版，區塊對不上了，所以這裡只標出位置，不連到學習單的區塊。
        </p>
      )}
      {check?.status === "running" && <Loading label="Manna 正在檢核初稿…" />}
      {check?.status === "failed" && <ErrorText message={check.error} />}
      {!check && <p className="field-hint">這份初稿還沒有檢核結果，可以回到初稿檢核按「開始檢核」。</p>}
      {done && (
        <>
          {carried && (
            <p className="field-hint">這是第 {done.version_no} 版的檢核結果，初稿已經改到第 {version} 版。</p>
          )}
          {done.core_used && <p className="field-hint">已用單元 CoRe 對照項目 1–2、23–24、30。</p>}
          {sameVersion && blockIds.length > 0 && (
            <p className="field-hint">點「建議改在區塊 X」，會跳到學習單裡對應的區塊。</p>
          )}
          <CheckResults detail={detail} check={done} canDecide={canDecide} onDecide={decide}
            linkable={(letter) => blockFor(letter) !== null}
            onEvidence={(evidence) => { const id = blockFor(evidence.block); if (id) onShowBlock(id); }}
            onFix={(fix) => { const id = blockFor(fix.block); if (id) onShowBlock(id); }} />
        </>
      )}
    </div>
  );
}
