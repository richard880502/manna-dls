import { useCallback, useEffect, useMemo, useState } from "react";
import { ApiError, api, errorMessage } from "../../api/client";
import type { ResourceCard, ResourceQuery } from "../../api/types";

interface Loaded {
  /** The query (and retry count) this was loaded for: a different one is loading again. */
  key: string;
  items: ResourceCard[];
  total: number;
  unavailable: number;
  error: string | null;
}

/**
 * The pages of the resource wall (探索) or of the saved resources (我的收藏), with 顯示更多, and the
 * 收藏 toggle (optimistic, like the worksheet tiles; a 404 takes the card out).
 */
export function useResourceList(kind: "explore" | "saved" | "teacher", query: ResourceQuery, teacher = "") {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [moreError, setMoreError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  // Kept stable per list, since the effect below loads again whenever it changes.
  const fetcher = useMemo(
    () =>
      kind === "teacher"
        ? (q: ResourceQuery) => api.community.teacherResources(teacher, q)
        : kind === "explore"
          ? api.community.resources.explore
          : api.community.resources.saved,
    [kind, teacher],
  );
  const { q, sort } = query;
  const key = JSON.stringify([kind, teacher, q, sort, attempt]);

  useEffect(() => {
    let alive = true;
    fetcher({ q, sort })
      .then((page) => {
        if (alive)
          setLoaded({ key, items: page.items, total: page.total, unavailable: page.unavailable ?? 0, error: null });
      })
      .catch((err: unknown) => {
        if (alive) setLoaded({ key, items: [], total: 0, unavailable: 0, error: errorMessage(err) });
      });
    return () => {
      alive = false;
    };
  }, [fetcher, key, q, sort]);

  const current = loaded !== null && loaded.key === key ? loaded : null;

  const loadMore = useCallback(async () => {
    if (current === null) return;
    setLoadingMore(true);
    setMoreError(null);
    try {
      const page = await fetcher({ q, sort, offset: current.items.length });
      setLoaded((now) =>
        now === null || now.key !== key
          ? now
          : {
              ...now,
              total: page.total,
              items: [...now.items, ...page.items.filter((c) => !now.items.some((x) => x.id === c.id))],
            },
      );
    } catch (err) {
      setMoreError(errorMessage(err));
    } finally {
      setLoadingMore(false);
    }
  }, [fetcher, current, key, q, sort]);

  /** Changes one card in place, or takes it out (`null`: no longer there). */
  const patch = useCallback((id: number, change: Partial<ResourceCard> | null) => {
    setLoaded((now) =>
      now === null
        ? now
        : {
            ...now,
            items:
              change === null
                ? now.items.filter((c) => c.id !== id)
                : now.items.map((c) => (c.id === id ? { ...c, ...change } : c)),
          },
    );
  }, []);

  const toggleSave = useCallback(
    async (card: ResourceCard) => {
      const saving = !card.saved;
      setBusyId(card.id);
      setActionError(null);
      patch(card.id, { saved: saving, saves: saving ? card.saves + 1 : Math.max(0, card.saves - 1) });
      try {
        await (saving ? api.community.resources.save(card.id) : api.community.resources.unsave(card.id));
      } catch (err) {
        if (err instanceof ApiError && err.status === 404) patch(card.id, null);
        else patch(card.id, { saved: card.saved, saves: card.saves });
        setActionError(errorMessage(err));
      } finally {
        setBusyId(null);
      }
    },
    [patch],
  );

  return {
    items: current?.items ?? null,
    total: current?.total ?? 0,
    unavailable: current?.unavailable ?? 0,
    error: current?.error ?? moreError,
    actionError,
    busyId,
    loadingMore,
    loadMore,
    patch,
    toggleSave,
    retry: () => setAttempt((n) => n + 1),
  };
}
