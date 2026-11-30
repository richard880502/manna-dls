import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../api/client";

interface Page<T, Cursor> {
  items: T[];
  next: Cursor | null;
  total?: number;
}

/** A filter change starts at the first page and discards results from earlier filters. */
export function usePagedList<T, Cursor>({
  key,
  first,
  fetchPage,
  keepPrevious = false,
}: {
  key: string;
  first: Cursor;
  fetchPage: (cursor: Cursor) => Promise<Page<T, Cursor>>;
  keepPrevious?: boolean;
}) {
  const scope = useMemo(() => ({ key }), [key]);
  const latest = useRef({ scope, fetchPage });
  useLayoutEffect(() => {
    latest.current = { scope, fetchPage };
  }, [scope, fetchPage]);

  const pending = useRef<{ scope: typeof scope } | null>(null);
  const [data, setData] = useState<{ scope: typeof scope; page: Page<T, Cursor> } | null>(null);
  const [status, setStatus] = useState<{ scope: typeof scope; loading: boolean; error: string | null } | null>(null);

  const load = useCallback((cursor: Cursor, append: boolean) => {
    if (pending.current?.scope === scope) return;
    const request = { scope };
    pending.current = request;
    const current = () => pending.current === request && latest.current.scope === scope;
    setStatus({ scope, loading: true, error: null });

    void Promise.resolve().then(async () => {
      if (!current()) return;
      try {
        const page = await latest.current.fetchPage(cursor);
        if (current()) {
          setData((previous) => ({
            scope,
            page: append && previous?.scope === scope
              ? { ...page, items: [...previous.page.items, ...page.items] }
              : page,
          }));
          setStatus({ scope, loading: false, error: null });
        }
      } catch (error) {
        if (current()) setStatus({ scope, loading: false, error: errorMessage(error) });
      } finally {
        if (pending.current === request) pending.current = null;
      }
    });
  }, [scope]);

  useEffect(() => {
    load(first, false);
    return () => {
      if (pending.current?.scope === scope) pending.current = null;
    };
  }, [first, load, scope]);

  const patch = useCallback((update: (item: T) => T | null) => {
    setData((previous) => {
      if (!previous) return previous;
      const items = previous.page.items.map(update);
      if (items.every((item, index) => item === previous.page.items[index])) return previous;
      return { ...previous, page: { ...previous.page, items: items.filter((item): item is T => item !== null) } };
    });
  }, []);

  const currentPage = data?.scope === scope ? data.page : null;
  const page = currentPage ?? (keepPrevious ? data?.page ?? null : null);
  const next = currentPage?.next ?? null;

  return {
    items: page?.items ?? null,
    total: page?.total,
    loading: currentPage === null,
    busy: status?.scope !== scope || status.loading,
    error: status?.scope === scope ? status.error : null,
    hasMore: next !== null,
    more: () => { if (next !== null) load(next, true); },
    patch,
  };
}
