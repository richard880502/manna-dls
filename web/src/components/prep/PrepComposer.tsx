import { useState, type FormEvent, type KeyboardEvent } from "react";
import { Icon } from "../Icon";
import { api, errorMessage } from "../../api/client";
import type { CreatePrepTurnRequest, PrepTurn } from "../../api/types";
import { ErrorText } from "../common";
import { IMAGE_PRIVACY_NOTE } from "../../lib/prepImages";
import { scrollToEl } from "../../lib/scroll";
import { AttachButton, AttachedThumbs, useImageAttach, useImageDrop } from "./ImageAttach";
import { habitWordsSent } from "../../lib/memory";
import { MemorySuggestionCards, useMemorySuggestions } from "../memory/MemorySuggestions";
import { CHAT_PLACEHOLDER, WORKING_LINE } from "../../lib/prep";
import type { RefObject } from "react";

export interface PrepTarget {
  worksheetId: number;
  blockId: string;
  name: string;
}

export function PrepComposer({
  id,
  ids,
  draftRef,
  prefill = null,
  target,
  setTarget,
  canAttach,
  currentSheet,
  selection: { sheetTurn, latestSheet },
  status: { running, sending, locked, error, waitLine = null },
  actions: { send, setSending, setSendError, onProposal },
  suggestions: { items: reviseSuggestions, drop: dropSuggestion, reload },
}: {
  id: number;
  ids: string;
  draftRef: RefObject<HTMLTextAreaElement | null>;
  /** Words put in the bar from outside it (filled in, not sent); a new `seq` puts them again. */
  prefill?: { text: string; seq: number } | null;
  target: PrepTarget | null;
  setTarget: (target: PrepTarget | null) => void;
  canAttach: boolean;
  currentSheet: { title: string } | null;
  selection: { sheetTurn: PrepTurn | null; latestSheet: PrepTurn | null };
  /**
   * `waitLine`: why nothing can be sent although no turn is running (the worksheet beside it is
   * being made, or not made yet, #345); it stands where 「Manna 做完後就能送出」 does.
   */
  status: { running: boolean; sending: boolean; locked: boolean; error: string | null; waitLine?: string | null };
  actions: {
    send: (body: CreatePrepTurnRequest) => Promise<boolean>;
    setSending: (sending: boolean) => void;
    setSendError: (message: string | null) => void;
    onProposal: (worksheetId: number) => void;
  };
  suggestions: ReturnType<typeof useMemorySuggestions>;
}) {
  // A taller composer for long instructions (the expand corner, as in chat composers).
  const [composerTall, setComposerTall] = useState(false);
  const [draft, setDraft] = useState("");
  // New words from outside the bar replace the draft (adjusted while rendering, not in an effect).
  const [seenPrefill, setSeenPrefill] = useState(prefill);
  if (prefill !== seenPrefill) {
    setSeenPrefill(prefill);
    if (prefill) setDraft(prefill.text);
  }
  const attach = useImageAttach(id);
  const drop = useImageDrop(canAttach && !locked, attach.add);

  async function reviseTarget(t: PrepTarget, instruction: string) {
    setSending(true);
    setSendError(null);
    try {
      await api.reviseWorksheetBlock(t.worksheetId, t.blockId, {
        instruction,
        ...(attach.imageIds.length > 0 ? { image_ids: attach.imageIds } : {}),
      });
      attach.clear();
      habitWordsSent();
      onProposal(t.worksheetId);
      setTarget(null);
      setDraft("");
      scrollToEl(document.getElementById(`sheet-block-${t.blockId}`), "center");
    } catch (err) {
      setSendError(errorMessage(err));
    } finally {
      setSending(false);
    }
  }

  async function sendDraft(event?: FormEvent) {
    event?.preventDefault();
    const text = draft.trim();
    if (!text || locked || (canAttach && attach.uploading)) return;
    if (target) {
      await reviseTarget(target, text);
      return;
    }
    // Free text is always a chat turn: Manna answers, changes the worksheet, or both.
    const body: CreatePrepTurnRequest = {
      kind: "chat",
      request: text,
      ...(sheetTurn?.worksheet && latestSheet && sheetTurn.id !== latestSheet.id
        ? { worksheet_id: sheetTurn.worksheet.id }
        : {}),
      ...(canAttach && attach.imageIds.length > 0 ? { image_ids: attach.imageIds } : {}),
    };
    if (await send(body)) {
      setDraft("");
      attach.clear();
    }
  }

  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
    e.preventDefault();
    // While Manna works the teacher may keep typing; only sending waits (sendDraft also checks).
    if (locked) return;
    void sendDraft();
  }

  return (
    <form className="prep-bottom" onSubmit={(e) => void sendDraft(e)}>
      {/* From 「改這一區」 (on a card above or from this bar): asked here, where she is typing. */}
      <MemorySuggestionCards items={reviseSuggestions} onDone={dropSuggestion} onRemembered={reload} />
      <ErrorText message={error} />
      {/* Beside the conversation the worksheet itself is in view; only its own tab needs the name. */}
      {currentSheet && !target && (
        <p className="prep-current-sheet">目前的學習單：{currentSheet.title}</p>
      )}
      {target && (
        <p className="prep-target" role="status">
          <span className="prep-target-chip">
            針對 {target.name}
            <button
              type="button"
              className="text-link is-plain"
              aria-label={`不要只改 ${target.name}`}
              onClick={() => setTarget(null)}
            >
              <Icon name="close" className="is-glyph" />
            </button>
          </span>
          <span className="field-hint">只改這一區；Manna 改好後先給你看，按「採用」才會寫入學習單。</span>
        </p>
      )}
      {/* One rounded box, like the chat composers teachers already know: the text on top, the
          mode switch bottom-left, the send button bottom-right. */}
      <div
        className="prep-composer"
        data-tall={composerTall || undefined}
        data-dragging={(canAttach && drop.dragging) || undefined}
        onDragEnter={drop.onDragEnter}
        onDragOver={drop.onDragOver}
        onDragLeave={drop.onDragLeave}
        onDrop={drop.onDrop}
      >
        <label className="sr-only" htmlFor={`${ids}-draft`}>
          給 Manna 的話
        </label>
        <button
          type="button"
          className="prep-composer-size"
          aria-pressed={composerTall}
          aria-label={composerTall ? "縮小輸入框" : "放大輸入框"}
          title={composerTall ? "縮小輸入框" : "放大輸入框"}
          onClick={() => {
            setComposerTall((tall) => !tall);
            draftRef.current?.focus();
          }}
        >
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false">
            <path
              d={
                composerTall
                  ? "M4 14h6v6M20 10h-6V4M10 14l-6 6M14 10l6-6"
                  : "M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7"
              }
              fill="none"
              stroke="currentColor"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </button>
        {canAttach && <AttachedThumbs attach={attach} />}
        {canAttach && <ErrorText message={attach.error} />}
        <textarea
          id={`${ids}-draft`}
          ref={draftRef}
          rows={2}
          maxLength={2000}
          value={draft}
          readOnly={sending}
          placeholder={
            running
              ? WORKING_LINE
              : waitLine
                ? waitLine
                : target
                ? `想怎麼改 ${target.name}？例如：第 2 題太難，改簡單一點`
                : CHAT_PLACEHOLDER
          }
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={onKeyDown}
          onPaste={drop.onPaste}
        />
        <div className="prep-composer-tools">
          {canAttach && <AttachButton onFiles={attach.add} disabled={locked} />}
          {!running && !waitLine && (
            <span className="prep-composer-hint" aria-hidden="true">
              Enter 送出，Shift＋Enter 換行
            </span>
          )}
          {/* Always present, so the line is announced when it appears. */}
          <span className="prep-composer-wait" role="status">
            {running ? "Manna 做完後就能送出" : (waitLine ?? "")}
          </span>
          <button
            type="submit"
            className="prep-send"
            aria-label="送出"
            title="送出（Enter）"
            disabled={locked || draft.trim() === "" || (canAttach && attach.uploading)}
          >
            <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" focusable="false">
              <path
                d="M12 19V5M5.5 11.5 12 5l6.5 6.5"
                fill="none"
                stroke="currentColor"
                strokeWidth="2.2"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </button>
        </div>
      </div>
      {canAttach && (attach.imageIds.length > 0 || attach.uploading || drop.dragging) && (
        <p className="prep-attach-note">{IMAGE_PRIVACY_NOTE}</p>
      )}
    </form>
  );
}
