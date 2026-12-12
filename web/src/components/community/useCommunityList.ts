import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityCard, CommunityQuery } from "../../api/types";
import { useLoadMore } from "./useLoadMore";

interface Loaded {
  /** The query (and retry count) this was loaded for: a different one is loading again. */
  key: string;
  items: CommunityCard[];
  total: number;
  unavailable: number;
  error: string | null;
}

/** Which list: 探索, 我的收藏, or the worksheets of one card (`teacher` is its key, #313). */
export type CommunityListKind = "explore" | "saved" | "teacher";

/** The pages of 探索, 我的收藏 or a card: the first page for a query, and 顯示更多 after it. */
export function useCommunityList(kind: CommunityListKind, query: CommunityQuery, teacher = "") {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [attempt, setAttempt] = useState(0);
  // Kept stable per list, since the effect below loads again whenever it changes.
  const fetcher = useMemo(
    () =>
      kind === "teacher"
        ? (q: CommunityQuery) => api.community.teacherWorksheets(teacher, q)
        : kind === "explore"
          ? api.community.explore
          : api.community.saved,
    [kind, teacher],
  );
  const { q, sort, output, level } = query;
  const key = JSON.stringify([kind, teacher, q, sort, output, level, attempt]);

  useEffect(() => {
    let alive = true;
    fetcher({ q, sort, output, level })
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
  }, [fetcher, key, q, sort, output, level]);

  const current = loaded !== null && loaded.key === key ? loaded : null;

  const fetchPage = useCallback(
    (offset: number) => fetcher({ q, sort, output, level, offset }),
    [fetcher, q, sort, output, level],
  );
  const { loadMore, loadingMore, moreError } = useLoadMore(current, key, fetchPage, setLoaded);

  /** Changes one tile in place (a save toggled), or takes it out (`null`: no longer there). */
  const patch = useCallback((id: number, change: Partial<CommunityCard> | null) => {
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

  return {
    items: current?.items ?? null,
    total: current?.total ?? 0,
    unavailable: current?.unavailable ?? 0,
    error: current?.error ?? moreError,
    loadingMore,
    loadMore,
    patch,
    retry: () => setAttempt((n) => n + 1),
  };
}
