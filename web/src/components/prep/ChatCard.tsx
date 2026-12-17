import { useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import type {
  PrepChatResult,
} from "../../api/types";
import { useConfirmFocus } from "../../lib/useConfirmFocus";
import {
  paragraphsOf,
} from "../../lib/prep";
import { VersionHistoryDialog } from "../worksheet/VersionHistory";
import { SectionTools } from "./SectionTools";

/**
 * 備課對話 (tool chat): Manna's answer in paragraphs, the follow-up questions, what this turn
 * changed in the worksheet (with 復原這一輪, confirmed in the page), and what could not be changed.
 */
export function ChatCard({
  result,
  interactionId,
  disabled,
  onFollowUp,
  onUndo,
  onShowBlock,
  onShowSheet,
  worksheetId,
  onVersionRestored,
}: {
  result: PrepChatResult;
  interactionId: number | null;
  disabled: boolean;
  onFollowUp: (question: string) => void;
  /** Undoes the turn; rejects with the server's reason (409) when it cannot. */
  onUndo: () => Promise<void>;
  /** A change was clicked: the worksheet preview scrolls to that block. */
  onShowBlock: (blockId: string) => void;
  /** Narrow screens only: the worksheet is another tab, so offer to go there after a change. */
  onShowSheet?: (firstBlockId: string | null) => void;
  /** The worksheet this turn changed; with it, 「產生了第 N 版」 opens 版本紀錄 at that version. */
  worksheetId?: number | null;
  /** 版本紀錄 restored a version from here: the page reads the worksheet again. */
  onVersionRestored?: () => void;
}) {
  const [historyAt, setHistoryAt] = useState<number | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [undoing, setUndoing] = useState(false);
  const answerRef = useRef<HTMLDivElement>(null);
  // 復原 opens on 不復原; cancelling returns to the button; once undone the card itself takes focus.
  const { triggerRef, safeRef } = useConfirmFocus(confirming, () => answerRef.current);
  const [undoError, setUndoError] = useState<string | null>(null);
  const changes = result.changes ?? [];
  const notApplied = result.not_applied ?? [];
  const followUps = result.follow_ups ?? [];

  async function undo() {
    setUndoing(true);
    setUndoError(null);
    try {
      await onUndo();
      setConfirming(false);
    } catch (err) {
      setUndoError(errorMessage(err));
      setConfirming(false);
    } finally {
      setUndoing(false);
    }
  }

  return (
    <div className="prep-answer prep-chat" ref={answerRef} tabIndex={-1}>
      {paragraphsOf(result.answer).map((p, i) => (
        // oxlint-disable-next-line react/no-array-index-key -- paragraphs have no id; order is the identity
        <p key={i} className="prep-pre">
          {p}
        </p>
      ))}
      {changes.length > 0 && (
        <section className="prep-section prep-chat-changes" aria-label="這一輪改了">
          <h4 className="prep-subhead">這一輪改了</h4>
          <ul className="prep-changed-list">
            {changes.map((c, i) => (
              // oxlint-disable-next-line react/no-array-index-key -- a label can repeat; order is the identity
              <li key={i}>
                {c.block_id ? (
                  <button type="button" className="text-link" onClick={() => onShowBlock(c.block_id!)}>
                    {c.label}
                  </button>
                ) : (
                  <strong>{c.label}</strong>
                )}
                ：{c.summary}
              </li>
            ))}
          </ul>
          {result.version_no !== null &&
            (worksheetId ? (
              <button type="button" className="text-link" onClick={() => setHistoryAt(result.version_no!)}>
                產生了第 {result.version_no} 版
              </button>
            ) : (
              <p className="quiet-note">已存成第 {result.version_no} 版。</p>
            ))}
          {onShowSheet && (
            <button
              type="button"
              className="text-link"
              onClick={() => onShowSheet(changes.find((c) => c.block_id)?.block_id ?? null)}
            >
              學習單已更新，去看
            </button>
          )}
        </section>
      )}
      {notApplied.length > 0 && (
        <ul className="prep-not-applied">
          {notApplied.map((n, i) => (
            // oxlint-disable-next-line react/no-array-index-key -- a label can repeat; order is the identity
            <li key={i}>
              沒有改成：{n.label}（{n.reason}）
            </li>
          ))}
        </ul>
      )}
      {result.version_no !== null && result.undoable && (
        <div className="prep-undo">
          {confirming ? (
            <span role="group" aria-label="確認復原">
              復原這一輪的修改？學習單會回到改之前的樣子（會存成新的一版）。
              <button
                type="button"
                className="text-link is-danger"
                aria-disabled={undoing || undefined}
                onClick={() => {
                  if (!undoing) void undo();
                }}
              >
                確定復原
              </button>
              <button
                type="button"
                className="text-link is-plain"
                ref={safeRef}
                aria-disabled={undoing || undefined}
                onClick={() => {
                  if (!undoing) setConfirming(false);
                }}
              >
                不復原
              </button>
            </span>
          ) : (
            <button
              type="button"
              className="secondary-button small-button"
              ref={triggerRef}
              disabled={disabled}
              onClick={() => setConfirming(true)}
            >
              復原這一輪
            </button>
          )}
        </div>
      )}
      {result.version_no !== null && !result.undoable && result.undo_blocked && !result.undone && (
        <p className="quiet-note prep-undo-blocked">
          這一輪之後學習單又改過，所以不能整輪復原。
          {worksheetId && result.version_no > 1 && (
            <>
              要回到這一輪之前的樣子，可以
              <button type="button" className="text-link" onClick={() => setHistoryAt(result.version_no! - 1)}>
                到版本紀錄看第 {result.version_no - 1} 版
              </button>
              ，再按「還原成這一版」。
            </>
          )}
        </p>
      )}
      {historyAt !== null && worksheetId && (
        <VersionHistoryDialog
          worksheetId={worksheetId}
          initialVersionNo={historyAt}
          onClose={() => setHistoryAt(null)}
          onRestored={() => {
            setHistoryAt(null);
            onVersionRestored?.();
          }}
        />
      )}
      {result.undone && <p className="quiet-note">這一輪的修改已經復原。</p>}
      {undoError && (
        <p className="error-text" role="alert">
          {undoError}
        </p>
      )}
      <SectionTools name="這個回答" text={result.answer} interactionId={interactionId} />
      <FollowUps questions={followUps} disabled={disabled} onFollowUp={onFollowUp} />
    </div>
  );
}

/**
 * 接著可以問：Manna's suggested next questions under an answer (#330). They are what a teacher
 * presses most, so they are Manna's gold chips under a label, one per line (a long one wraps
 * without making its neighbours uneven), set apart from the quiet 複製／有幫助／不合用 above.
 */
export function FollowUps({
  questions,
  disabled,
  onFollowUp,
}: {
  questions: string[];
  disabled: boolean;
  onFollowUp: (question: string) => void;
}) {
  if (questions.length === 0) return null;
  return (
    <div className="prep-follow-ups">
      <p className="prep-next-label" aria-hidden="true">
        接著可以問：
      </p>
      <div className="prep-chips is-stacked" role="group" aria-label="接著問">
        {questions.map((q) => (
          <button key={q} type="button" className="prep-chip" disabled={disabled} onClick={() => onFollowUp(q)}>
            {q}
          </button>
        ))}
      </div>
    </div>
  );
}
