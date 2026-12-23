import { useCallback, useState, type Dispatch, type SetStateAction } from "react";
import { errorMessage } from "../../api/client";

/** What a paged list keeps: the query it was loaded for, the items so far and the total. */
interface PagedList<T> {
  key: string;
  items: T[];
  total: number;
}

/**
 * 顯示更多 for a paged list: the next page from `offset` = the items so far. Only items not
 * already in the list are added and the total is updated; if the query changed (`key`) meanwhile,
 * the page is dropped. `patch` changes one item of the list in place, or takes it out (`null`).
 */
export function useLoadMore<T extends { id: number }, L extends PagedList<T>>(
  current: L | null,
  key: string,
  fetchPage: (offset: number) => Promise<{ items: T[]; total: number }>,
  setLoaded: Dispatch<SetStateAction<L | null>>,
) {
  const [loadingMore, setLoadingMore] = useState(false);
  const [moreError, setMoreError] = useState<string | null>(null);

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
  }, [current, key, fetchPage, setLoaded]);

  /** Changes one item in place (a save toggled), or takes it out (`null`: no longer there). */
  const patch = useCallback(
    (id: number, change: Partial<T> | null) => {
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
    },
    [setLoaded],
  );

  return { loadMore, loadingMore, moreError, patch };
}
