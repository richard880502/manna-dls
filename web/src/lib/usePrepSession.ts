import { useLoadRetry } from "./useLoad";
import { usePoll } from "./usePoll";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { CreatePrepTurnRequest, PrepSession, PrepTurn } from "../api/types";
import { scrollToEl, scrollToIdWhenReady, whenVisible } from "./scroll";
import { habitWordsSent } from "./memory";
import { chatResult, isWorksheetKind, prepConfig, replyOf, SOURCE_TURN_ID, type SheetFlush } from "./prep";
import type { RefObject } from "react";

/** How long changed blocks stay highlighted after a revision. */
const FLASH_MS = 4000;
const FLASH_FALLBACK_MS = 60_000;

/**
 * For each revise or chat turn, the worksheet it applies to: the latest worksheet before it, else the
 * worksheet the conversation was opened for (`initial`).
 */
export function reviseTargets(turns: PrepTurn[], initial: number | null = null): Map<number, number> {
  const target = new Map<number, number>();
  let current: number | null = initial;
  for (const t of turns) {
    if (isWorksheetKind(t.kind) && t.worksheet) current = t.worksheet.id;
    if ((t.kind === "revise" || t.kind === "chat") && current !== null) target.set(t.id, current);
  }
  return target;
}

export function usePrepSession(id: number, editFlush: RefObject<SheetFlush | null>, openedWorksheetId?: number) {
  const [session, setSession] = useState<PrepSession | null>(null);
  const { loadError, setLoadError, attempt, retryLoad } = useLoadRetry();
  const [sending, setSending] = useState(false);
  const [sendError, setSendError] = useState<string | null>(null);
  const [pollError, setPollError] = useState<string | null>(null);
  const [flash, setFlash] = useState<{ worksheetId: number; ids: ReadonlySet<string> } | null>(null);
  const [undone, setUndone] = useState(0);
  // The worksheet shown beside the conversation: the turn the teacher chose, else the latest one.
  const [pickedTurn, setPickedTurn] = useState<number | null>(null);

  const previous = useRef<PrepSession | null>(null);
  // A turn that appeared after the page loaded is scrolled into view, so the teacher sees it start.
  const [arrived, setArrived] = useState<number | null>(null);

  const apply = useCallback((next: PrepSession) => {
    // A revision that just finished: its blocks light up for a moment in the worksheet above.
    const before = previous.current;
    if (before) {
      const fresh = next.turns.find((t) => !before.turns.some((p) => p.id === t.id));
      if (fresh) setArrived(fresh.id);
      if (fresh && isWorksheetKind(fresh.kind)) setPickedTurn(null);
      const targets = reviseTargets(next.turns, next.source_worksheet?.id ?? null);
      for (const t of next.turns) {
        const was = before.turns.find((p) => p.id === t.id);
        const reply = replyOf(t);
        const chat = chatResult(t);
        const changedIds =
          reply?.changed_block_ids ?? (chat ? chat.changes.flatMap((c) => (c.block_id ? [c.block_id] : [])) : []);
        const wsId = targets.get(t.id);
        if (t.status === "done" && was?.status !== "done" && changedIds.length > 0 && wsId) {
          setFlash({ worksheetId: wsId, ids: new Set(changedIds) });
        }
      }
    } else if (openedWorksheetId !== undefined) {
      const opened = [...next.turns].reverse().find((t) => isWorksheetKind(t.kind) && t.worksheet?.id === openedWorksheetId);
      setPickedTurn(next.source_worksheet?.id === openedWorksheetId ? SOURCE_TURN_ID : opened?.id ?? null);
    }
    previous.current = next;
    setSession(next);
  }, [openedWorksheetId]);

  useEffect(() => {
    let alive = true;
    api
      .getPrepSession(id)
      .then((s) => alive && apply(s))
      .catch((err: unknown) => alive && setLoadError(errorMessage(err)));
    return () => {
      alive = false;
    };
  }, [id, apply, attempt, setLoadError]);

  // While a turn runs, ask again every couple of seconds; stop as soon as nothing runs. The last
  // turn's progress may stay open a little longer (its pictures, its SIOP 自我檢核): follow it too.
  const lastTurn = session?.turns[session.turns.length - 1];
  const following = !!session?.running || lastTurn?.progress?.status === "running";
  const refreshSession = useCallback(() => {
    api
      .getPrepSession(id)
      .then(apply)
      .catch((err: unknown) => setSendError(errorMessage(err)));
  }, [id, apply]);
  usePoll(following, async (signal) => {
    try {
      const next = await api.getPrepSession(id);
      if (signal.aborted) return;
      apply(next);
      setPollError(null);
      return next.running || next.turns.at(-1)?.progress?.status === "running";
    } catch (err) {
      if (!signal.aborted) setPollError(errorMessage(err));
    }
  }, () => prepConfig.pollMs, { scope: id });

  useEffect(() => {
    if (arrived === null) return;
    scrollToEl(document.getElementById(`prep-turn-${arrived}`), "start");
  }, [arrived]);

  // A chat turn changed blocks: the preview scrolls to the first one once its new version is in
  // the page (once; it gives way when the teacher scrolls, points or types), and the highlight
  // runs for FLASH_MS from the moment that block is on screen, not from the end of the turn.
  useEffect(() => {
    const first = flash ? [...flash.ids][0] : undefined;
    if (!first) return undefined;
    let unwatch: (() => void) | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const clear = () => setFlash(null);
    const cancel = scrollToIdWhenReady(`sheet-block-${first}`, {
      onScrolled: (el) => {
        unwatch?.();
        unwatch = whenVisible(el, () => {
          if (timer !== undefined) clearTimeout(timer);
          timer = setTimeout(clear, FLASH_MS);
        });
      },
    });
    // Never seen (a hidden tab, a block that is gone): the highlight does not stay forever.
    const fallback = setTimeout(clear, FLASH_FALLBACK_MS);
    return () => {
      cancel();
      unwatch?.();
      clearTimeout(fallback);
      if (timer !== undefined) clearTimeout(timer);
    };
  }, [flash]);

  async function send(body: CreatePrepTurnRequest): Promise<boolean> {
    setSending(true);
    setSendError(null);
    try {
      // Edits made by hand are saved first: the turn starts from the version the teacher sees.
      const unsaved = await editFlush.current?.();
      if (unsaved) {
        setSendError(`學習單的修改還沒存好，所以先不送出：${unsaved}`);
        return false;
      }
      apply(await api.createPrepTurn(id, body));
      // What the teacher typed is also read for habits (the suggestions ask again).
      if (body.kind === "chat") habitWordsSent();
      return true;
    } catch (err) {
      setSendError(errorMessage(err));
      return false;
    } finally {
      setSending(false);
    }
  }

  /** 復原這一輪: the worksheet goes back; the session and the preview are read again. */
  async function undoTurn(turnId: number) {
    await api.undoPrepTurn(id, turnId);
    setUndone((n) => n + 1);
    apply(await api.getPrepSession(id));
  }

  /** 版本紀錄 (opened from a chat card) restored a version: the preview and the session are read again. */
  function afterVersionRestore() {
    setUndone((n) => n + 1);
    refreshSession();
  }

  return {
    session, apply, loadError, retryLoad, sending, setSending, sendError, setSendError, pollError,
    lastTurn, following, refreshSession, flash, pickedTurn, setPickedTurn, send,
    undoTurn, undone, afterVersionRestore,
  };
}
