import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ResourceCard, ResourceQuery } from "../../api/types";
import { toggleSaved } from "./useCardActions";
import { useLoadMore } from "./useLoadMore";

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

  const fetchPage = useCallback((offset: number) => fetcher({ q, sort, offset }), [fetcher, q, sort]);
  const { loadMore, loadingMore, moreError, patch } = useLoadMore(current, key, fetchPage, setLoaded);

  const toggleSave = useCallback(
    (card: ResourceCard) => toggleSaved(card, api.community.resources, patch, setBusyId, setActionError),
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
