import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ApiError, api, errorMessage } from "../../api/client";
import type { MemoryCandidate, MemoryState } from "../../api/types";

/** Why a queued habit that would replace a 停用ed one is not remembered any more. */
const REPLACED_GONE = "它要取代的習慣已經停用了";

/**
 * A habit Manna wrote from the teacher's words and the teacher confirmed on 我的備課偏好. It is
 * remembered only when the page is saved (「儲存我的偏好」, #285); `text` is what was typed, put
 * back in the box by 重新整理 when remembering it failed.
 */
export interface QueuedHabit {
  candidate: MemoryCandidate;
  text: string;
  /**
   * Why remembering it failed (the last save, or the habit it replaces was 停用ed): it is not sent
   * again; the teacher puts its words back in the box (重新整理) or drops it.
   */
  error?: string;
}

export interface QueuedHabitsResult {
  saved: number;
  /** Confirmed a habit that was already remembered word for word. */
  unchanged: number;
  /**
   * What the server refused. `retry` is true when the reason a retry can fix (a network error, a
   * 5xx, 429): the habit stays in the queue without an error and is sent again at the next save.
   */
  failed: { statement: string; message: string; retry: boolean }[];
}

export interface Habits {
  data: MemoryState | null;
  setData: (update: (current: MemoryState | null) => MemoryState | null) => void;
  loadError: string | null;
  reload: () => Promise<void>;
  /** What the teacher is typing in 新增一個習慣. */
  draft: string;
  setDraft: (text: string) => void;
  /** The sentence Manna wrote from `draft`, waiting for 確認 or 不要這句. */
  candidate: MemoryCandidate | null;
  organise: () => Promise<void>;
  /** Queues the sentence Manna wrote; returns the statements of the queued habits it replaces. */
  accept: () => string[];
  reject: () => Promise<void>;
  queued: QueuedHabit[];
  unqueue: (candidateId: number) => void;
  /** 重新整理: puts a queued habit's words back in the box so they can be confirmed again. */
  rewrite: (candidateId: number) => boolean;
  /** After a habit is 停用ed: drops the waiting sentence and the queued habits that replace it. */
  dropReplacing: (memoryId: number) => number;
  saveQueued: () => Promise<QueuedHabitsResult>;
  /** Typed or written but not confirmed: saving the page cannot keep it. */
  unconfirmed: boolean;
  /** Anything the page would lose on leaving. */
  dirty: boolean;
}

/** The habits half of 我的備課偏好: the list, the box to add one and the confirmed ones waiting for 儲存. */
export function useHabits(): Habits {
  const [data, setDataState] = useState<MemoryState | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [draft, setDraftState] = useState("");
  const [candidate, setCandidate] = useState<MemoryCandidate | null>(null);
  const [queued, setQueued] = useState<QueuedHabit[]>([]);
  // Read by saveQueued after awaits: the queue as it is now, not as it was when the save began.
  const queuedRef = useRef(queued);
  useLayoutEffect(() => {
    queuedRef.current = queued;
  }, [queued]);

  useEffect(() => {
    let alive = true;
    api
      .memories()
      .then((d) => {
        if (alive) setDataState(d);
      })
      .catch((e: unknown) => {
        if (alive) setLoadError(errorMessage(e));
      });
    return () => {
      alive = false;
    };
  }, []);

  const reload = useCallback(async () => {
    setDataState(await api.memories());
    setLoadError(null);
  }, []);

  const setData = useCallback((update: (current: MemoryState | null) => MemoryState | null) => setDataState(update), []);

  /** Dropping a sentence Manna wrote is the teacher's answer: the server records it as not taken. */
  function cancel(id: number) {
    api.cancelMemory(id).catch(() => undefined);
  }

  function setDraft(text: string) {
    setDraftState(text);
    // Rewriting the words after 整理 drops that sentence.
    if (candidate) {
      cancel(candidate.id);
      setCandidate(null);
    }
  }

  async function organise() {
    setCandidate(await api.previewMemory(draft));
  }

  function accept(): string[] {
    if (!candidate) return [];
    const c = candidate;
    // Every preview is made against what the server has, not the queue: a queued habit this one
    // replaces can never be confirmed, so it is dropped instead of failing at save.
    const superseded = queuedRef.current.filter(
      (q) =>
        (c.kind && c.kind !== "custom" && q.candidate.kind === c.kind) ||
        (c.replaces_id !== null && q.candidate.replaces_id === c.replaces_id),
    );
    const dropped = new Set(superseded.map((h) => h.candidate.id));
    setQueued((q) => [...q.filter((h) => !dropped.has(h.candidate.id)), { candidate: c, text: draft }]);
    for (const h of superseded) cancel(h.candidate.id);
    setCandidate(null);
    setDraftState("");
    return superseded.map((h) => h.candidate.statement);
  }

  async function reject() {
    if (!candidate) return;
    const id = candidate.id;
    setCandidate(null);
    await api.cancelMemory(id);
  }

  function unqueue(candidateId: number) {
    setQueued((q) => q.filter((h) => h.candidate.id !== candidateId));
    cancel(candidateId);
  }

  /** Puts a queued habit's words back in the box; false when the box or a sentence is still busy. */
  function rewrite(candidateId: number): boolean {
    if (draft.trim() !== "" || candidate !== null) return false;
    const habit = queuedRef.current.find((h) => h.candidate.id === candidateId);
    if (!habit) return false;
    setDraftState(habit.text);
    setQueued((q) => q.filter((h) => h.candidate.id !== candidateId));
    cancel(candidateId);
    return true;
  }

  /** After 停用ing a habit: the sentence waiting and the queued ones that would replace it are stale. */
  function dropReplacing(memoryId: number): number {
    let affected = 0;
    if (candidate && candidate.replaces_id === memoryId) {
      cancel(candidate.id);
      setCandidate(null);
      affected += 1;
    }
    const stale = queuedRef.current.filter((h) => !h.error && h.candidate.replaces_id === memoryId);
    if (stale.length > 0) {
      const ids = new Set(stale.map((h) => h.candidate.id));
      setQueued((q) => q.map((h) => (ids.has(h.candidate.id) ? { ...h, error: REPLACED_GONE } : h)));
      affected += stale.length;
    }
    return affected;
  }

  async function saveQueued(): Promise<QueuedHabitsResult> {
    const result: QueuedHabitsResult = { saved: 0, unchanged: 0, failed: [] };
    // A habit that failed for a reason a retry cannot fix is not sent again: the teacher puts its
    // words back in the box.
    const pending = queuedRef.current.filter((h) => !h.error);
    if (pending.length === 0) return result;
    const failedMessages = new Map<number, string>();
    const retryable = new Set<number>();
    // One at a time, in the order confirmed.
    for (const habit of pending) {
      try {
        const saved = await api.confirmMemory(habit.candidate.id);
        if (saved.unchanged) result.unchanged += 1;
        else result.saved += 1;
      } catch (e) {
        const message = errorMessage(e);
        // Only a 4xx answer (the preview expired, what it replaces changed, the limit is reached)
        // needs a new 整理; anything else is worth sending again at the next save. A lost connection
        // comes as status 0.
        const canRetry = !(e instanceof ApiError) || e.status === 0 || e.status >= 500 || e.status === 429;
        if (canRetry) retryable.add(habit.candidate.id);
        result.failed.push({ statement: habit.candidate.statement, message, retry: canRetry });
        failedMessages.set(habit.candidate.id, message);
      }
    }
    const done = new Set(pending.filter((h) => !failedMessages.has(h.candidate.id)).map((h) => h.candidate.id));
    // A habit that was not remembered stays in the queue, with why it failed; one that failed for a
    // reason a retry can fix stays without an error, so the next save sends it again.
    setQueued((q) =>
      q
        .filter((h) => !done.has(h.candidate.id))
        .map((h) =>
          failedMessages.has(h.candidate.id) && !retryable.has(h.candidate.id)
            ? { ...h, error: failedMessages.get(h.candidate.id) }
            : h,
        ),
    );
    try {
      await reload();
    } catch (e) {
      setLoadError(errorMessage(e));
    }
    return result;
  }

  const unconfirmed = draft.trim() !== "" || candidate !== null;
  return {
    data,
    setData,
    loadError,
    reload,
    draft,
    setDraft,
    candidate,
    organise,
    accept,
    reject,
    queued,
    unqueue,
    rewrite,
    dropReplacing,
    saveQueued,
    unconfirmed,
    dirty: unconfirmed || queued.length > 0,
  };
}
