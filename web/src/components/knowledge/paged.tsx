import { usePagedList } from "../../lib/usePagedList";
import { count } from "./knowledgeLabels";

interface Listing<T> {
  total: number;
  items: T[];
}

/** The knowledge pages use an offset and show the server's total beside the load-more button. */
export function usePaged<T>(key: string, fetchPage: (offset: number) => Promise<Listing<T>>) {
  const page = usePagedList({
    key,
    first: 0,
    fetchPage: async (offset) => {
      const result = await fetchPage(offset);
      const consumed = offset + result.items.length;
      return { ...result, next: consumed < result.total ? consumed : null };
    },
  });
  const list = page.items && page.total !== undefined ? { items: page.items, total: page.total } : null;
  return { list, error: page.error, busy: page.busy, more: page.more };
}

export function ListFooter({
  list,
  busy,
  more,
  unit,
}: {
  list: Listing<unknown>;
  busy: boolean;
  more: () => void;
  unit: string;
}) {
  return (
    <p className="after-rows kb-more">
      <span className="quiet-note">
        顯示 {count(list.items.length)}／{count(list.total)} {unit}
      </span>
      {list.items.length < list.total && (
        <button type="button" className="text-link" disabled={busy} onClick={more}>
          {busy ? "載入中…" : "再看 20 筆"}
        </button>
      )}
    </p>
  );
}
