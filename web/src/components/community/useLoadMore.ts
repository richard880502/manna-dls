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
 * the page is dropped.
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

  return { loadMore, loadingMore, moreError };
}
