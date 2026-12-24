import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../../api/client";

interface Loaded<T> {
  /** The query (and retry count) this was loaded for: a different one is loading again. */
  key: string;
  items: T[];
  total: number;
  unavailable: number;
  error: string | null;
}

/**
 * The pages of a list of cards: the first page for a query, and 顯示更多 after it, the next page from
 * `offset` = the items so far. `list` names the query. `fetchPage` must be stable (useCallback) and
 * change only with the query, since the first page is loaded again whenever it changes.
 *
 * 顯示更多 adds only items not already in the list and updates the total; if the query changed
 * meanwhile, the page is dropped. `patch` changes one item of the list in place, or takes it out (`null`).
 */
export function useCardPages<T extends { id: number }>(
  list: string,
  fetchPage: (offset?: number) => Promise<{ items: T[]; total: number; unavailable?: number }>,
) {
  const [loaded, setLoaded] = useState<Loaded<T> | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [loadingMore, setLoadingMore] = useState(false);
  const [moreError, setMoreError] = useState<string | null>(null);
  const key = `${list}:${attempt}`;

  useEffect(() => {
    let alive = true;
    fetchPage()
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
  }, [fetchPage, key]);

  const current = loaded !== null && loaded.key === key ? loaded : null;

  const loadMore = useCallback(async () => {
    if (current === null) return;
    setLoadingMore(true);
    setMoreError(null);
    try {
      const page = await fetchPage(current.items.length);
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
  }, [current, key, fetchPage]);

  /** Changes one item in place (a save toggled), or takes it out (`null`: no longer there). */
  const patch = useCallback((id: number, change: Partial<T> | null) => {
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
