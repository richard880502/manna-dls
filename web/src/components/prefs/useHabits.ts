import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { MemoryCandidate, MemoryState } from "../../api/types";

/**
 * A habit Manna wrote from the teacher's words and the teacher confirmed on 我的備課偏好. It is
 * remembered only when the page is saved (「儲存我的偏好」, #285); `text` is what was typed, put
 * back in the box if remembering fails.
 */
export interface QueuedHabit {
  candidate: MemoryCandidate;
  text: string;
}

export interface QueuedHabitsResult {
  saved: number;
  /** Confirmed a habit that was already remembered word for word. */
  unchanged: number;
  failed: { statement: string; message: string }[];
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
  accept: () => void;
  reject: () => Promise<void>;
  queued: QueuedHabit[];
  unqueue: (candidateId: number) => void;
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

  function accept() {
    if (!candidate) return;
    setQueued((q) => [...q, { candidate, text: draft }]);
    setCandidate(null);
    setDraftState("");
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

  async function saveQueued(): Promise<QueuedHabitsResult> {
    const result: QueuedHabitsResult = { saved: 0, unchanged: 0, failed: [] };
    const pending = queuedRef.current;
    if (pending.length === 0) return result;
    const putBack: string[] = [];
    // One at a time, in the order confirmed: a later habit may replace an earlier one.
    for (const habit of pending) {
      try {
        const saved = await api.confirmMemory(habit.candidate.id);
        if (saved.unchanged) result.unchanged += 1;
        else result.saved += 1;
      } catch (e) {
        result.failed.push({ statement: habit.candidate.statement, message: errorMessage(e) });
        putBack.push(habit.text);
      }
    }
    const done = new Set(pending.map((h) => h.candidate.id));
    setQueued((q) => q.filter((h) => !done.has(h.candidate.id)));
    // A habit that was not remembered goes back in the box, to be written and confirmed again.
    if (putBack.length > 0) setDraftState((d) => (d.trim() ? d : putBack.join("\n")));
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
    saveQueued,
    unconfirmed,
    dirty: unconfirmed || queued.length > 0,
  };
}
