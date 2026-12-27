import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { api, errorMessage } from "../../api/client";
import type { MemoryCandidate, MemorySuggestion } from "../../api/types";
import { SENT_EVENT } from "../../lib/memory";
import { ErrorText, Notice } from "../common";
import { Dialog } from "../Dialog";
import { useAction } from "../../lib/useAction";
import { HabitPreview } from "./HabitPreview";

/** Manna detects in the background; ask again a few times after something was sent (tests shorten it). */
export const memorySuggestionsConfig = { pollAtMs: [2500, 7000, 18000, 40000] };

type Filter = { prepSessionId?: number; worksheetId?: number };

/**
 * The habit suggestions waiting for an answer for one 備課對話 or worksheet. They appear a few
 * seconds after the teacher sent something (the detection runs in the background), so the list
 * is read again at a few moments after `watch` changes or [`habitWordsSent`] is called. A failed
 * read shows nothing.
 */
export function useMemorySuggestions(filter: Filter, watch: string) {
  const [items, setItems] = useState<MemorySuggestion[]>([]);
  const [again, setAgain] = useState(0);
  const { prepSessionId, worksheetId } = filter;

  useEffect(() => {
    let alive = true;
    const load = () =>
      api
        .memorySuggestions({
          ...(prepSessionId ? { prep_session_id: prepSessionId } : {}),
          ...(worksheetId ? { worksheet_id: worksheetId } : {}),
        })
        .then(({ candidates }) => alive && setItems(candidates))
        // a suggestion is optional: no message when it cannot be read
        .catch(() => undefined);
    void load();
    const timers = memorySuggestionsConfig.pollAtMs.map((ms) => setTimeout(() => void load(), ms));
    return () => {
      alive = false;
      timers.forEach(clearTimeout);
    };
  }, [prepSessionId, worksheetId, watch, again]);

  // 「改這一區」 was sent somewhere on the page: its words may hold a habit, ask again.
  useEffect(() => {
    const askAgain = () => setAgain((n) => n + 1);
    window.addEventListener(SENT_EVENT, askAgain);
    return () => window.removeEventListener(SENT_EVENT, askAgain);
  }, []);

  const drop = useCallback((id: number) => setItems((prev) => prev.filter((c) => c.id !== id)), []);
  const reload = useCallback(() => setAgain((n) => n + 1), []);
  return { items, drop, reload };
}

type Props = {
  items: MemorySuggestion[];
  onDone: (id: number) => void;
  /** After 記住 (so a page can refresh what it shows). */
  onRemembered?: () => void;
};

const INTRO = "Manna 只會在你按「記住」後才記，可隨時停止使用。";

/** 「要記住這個習慣嗎？」 with 記住／不用／修改後記住, next to the message it came from. */
export function MemorySuggestionCards({ items, onDone, onRemembered }: Props) {
  const shown = useRef(new Set<number>());
  const [busy, setBusy] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notes, setNotes] = useState<{ id: number; text: string }[]>([]);

  const [editing, setEditing] = useState<MemorySuggestion | null>(null);

  // Logged once per suggestion, when it is on the page.
  useEffect(() => {
    for (const c of items) {
      if (shown.current.has(c.id)) continue;
      shown.current.add(c.id);
      api.memorySuggestionShown(c.id).catch(() => undefined);
    }
  }, [items]);

  async function act(c: MemorySuggestion, run: () => Promise<void>) {
    setBusy(c.id);
    setError(null);
    try {
      await run();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  const remember = (c: MemorySuggestion, keepBoth = false) =>
    act(c, async () => {
      const saved = await api.confirmMemory(c.id, keepBoth);
      onDone(c.id);
      setNotes((n) => [...n, { id: c.id, text: saved.unchanged ? "這個習慣本來就記住了。" : "已記住這個習慣，可以在「我的備課偏好 → 我的學習單設計習慣」修改或停用。" }]);
      onRemembered?.();
    });

  const dismiss = (c: MemorySuggestion) =>
    act(c, async () => {
      await api.cancelMemory(c.id);
      onDone(c.id);
    });

  const edit = (c: MemorySuggestion) =>
    act(c, async () => {
      await api.cancelMemory(c.id, true);
      onDone(c.id);
      setEditing(c);
    });

  const listed = items.length > 0 || notes.length > 0 || error !== null;
  if (!listed && !editing) return null;
  return (
    <>
      {listed && (
    <div className="memory-suggestions" role="region" aria-label="Manna 的習慣建議">
      {items.map((c) => {
        const similar = c.replaces_id !== null && c.replaces_statement !== null && c.kind === "custom";
        return (
        <div key={c.id} className="memory-suggestion" role="group" aria-label="習慣建議">
          <p className="memory-suggestion-ask">
            要記住這個習慣嗎？『<strong>{c.statement}</strong>』
          </p>
          {similar ? (
            <p className="field-hint">和這個習慣很像：『{c.replaces_statement}』</p>
          ) : (
            c.replaces_id !== null && c.replaces_statement && (
              <p className="field-hint">會取代：『{c.replaces_statement}』，舊的會保留在歷程。</p>
            )
          )}
          {c.intro && <p className="field-hint">{INTRO}</p>}
          <div className="memory-suggestion-actions">
            {similar ? (
              <>
                <button type="button" className="secondary-button small-button" disabled={busy !== null} onClick={() => void remember(c, false)}>
                  取代舊的
                </button>
                <button type="button" className="secondary-button small-button" disabled={busy !== null} onClick={() => void remember(c, true)}>
                  兩個都留
                </button>
              </>
            ) : (
              <button type="button" className="primary-button small-button" disabled={busy !== null} onClick={() => void remember(c)}>
                記住
              </button>
            )}
            <button type="button" className="secondary-button small-button" disabled={busy !== null} onClick={() => void dismiss(c)}>
              不用
            </button>
            <button type="button" className="text-link is-plain" disabled={busy !== null} onClick={() => void edit(c)}>
              修改後記住
            </button>
          </div>
        </div>
        );
      })}
      {notes.map((n) => (
        <Notice key={n.id} tone="success">
          {n.text}
        </Notice>
      ))}
      <ErrorText message={error} />
    </div>
      )}
      {editing &&
        createPortal(
        <HabitEditDialog
          start={editing}
          onClose={() => setEditing(null)}
          onSaved={(text) => {
            setEditing(null);
            setNotes((n) => [...n, { id: -Date.now(), text }]);
            onRemembered?.();
          }}
        />,
          document.body,
        )}
    </>
  );
}

/** The existing habit dialog: the suggestion's sentence is edited, previewed and confirmed again. */
function HabitEditDialog({
  start,
  onClose,
  onSaved,
}: {
  start: MemorySuggestion;
  onClose: () => void;
  onSaved: (message: string) => void;
}) {
  const [text, setText] = useState(start.statement);
  const [items, setItems] = useState<MemoryCandidate[]>([]);
  const [note, setNote] = useState<string | null>(null);
  // One of several was remembered: leaving the dialog says so.
  const rememberedRef = useRef(false);
  const { busy, error, run: runAction } = useAction();

  async function run(action: () => Promise<void>) {
    await runAction(() => action());
  }

  const saved = () => onSaved("已記住這個習慣。");

  const close = () => {
    for (const c of items) api.cancelMemory(c.id).catch(() => undefined);
    if (rememberedRef.current) saved();
    else onClose();
  };

  async function accept(c: MemoryCandidate, keepBoth: boolean) {
    await api.confirmMemory(c.id, keepBoth);
    rememberedRef.current = true;
    const remaining = items.filter((item) => item.id !== c.id);
    setItems(remaining);
    if (remaining.length === 0) saved();
  }

  async function reject(c: MemoryCandidate) {
    await api.cancelMemory(c.id);
    const remaining = items.filter((item) => item.id !== c.id);
    setItems(remaining);
    if (remaining.length === 0 && rememberedRef.current) saved();
  }

  return (
    <Dialog title="修改後記住" busy={busy} onClose={close}>
      <label className="field-label" htmlFor="memory-edit-draft">
        習慣
      </label>
      <textarea
        id="memory-edit-draft"
        value={text}
        maxLength={1000}
        rows={3}
        disabled={busy}
        onChange={(e) => {
          setText(e.target.value);
          if (items.length > 0) {
            for (const c of items) api.cancelMemory(c.id).catch(() => undefined);
            setItems([]);
            setNote(null);
          }
        }}
      />
      <button
        type="button"
        className="secondary-button"
        disabled={busy || !text.trim() || items.length > 0}
        onClick={() =>
          void run(async () => {
            const preview = await api.previewMemory(text);
            setItems(preview.candidates);
            setNote(preview.note);
          })
        }
      >
        {busy ? "Manna 整理中…" : "整理後讓我確認"}
      </button>
      <HabitPreview
        items={items}
        note={note}
        confirmLabel="確認並記住"
        replacedText={(c) => c.replaces_statement ?? null}
        busy={busy}
        onAccept={(c, keepBoth) => void run(() => accept(c, keepBoth))}
        onReject={(c) => void run(() => reject(c))}
      />
      <ErrorText message={error} />
      <button type="button" className="text-link is-plain" disabled={busy} onClick={close}>
        取消
      </button>
    </Dialog>
  );
}
