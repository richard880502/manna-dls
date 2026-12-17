import { useId, useState, type ReactNode } from "react";
import type { ResourceCard, ResourceSort } from "../../api/types";
import { ErrorText, LoadError, Loading } from "../common";
import { SearchField } from "../search/SearchField";
import { useSearchSort } from "../search/useSearchSort";
import { useSearchText } from "../search/useSearchText";
import { ResourceTile } from "./ResourceCard";
import { ResourceDetailDialog } from "./ResourceDetail";
import { useResourceList } from "./useResourceList";

/**
 * 資源 in 探索 (every shared resource, search and sort as on the worksheet wall), 我的收藏
 * (saved newest first) and a card (#313: `teacher` is its key; like 探索). A tile opens the
 * detail dialog.
 */
export function ResourceTab({
  kind,
  teacher = "",
  kindSelect,
}: {
  kind: "explore" | "saved" | "teacher";
  teacher?: string;
  /** 內容 (學習單／資源), given by the community page; first in the filter row (also on 我的收藏, which has no sort). */
  kindSelect?: ReactNode;
}) {
  const ids = useId();
  const search = useSearchText();
  const [sort, setSort, searching] = useSearchSort<ResourceSort>(search.q, "newest");
  const list = useResourceList(
    kind,
    { q: search.q || undefined, sort: kind === "saved" ? undefined : sort },
    teacher,
  );
  const [open, setOpen] = useState<ResourceCard | null>(null);
  const items = list.items;
  // The open dialog shows the live numbers of its tile (a save toggled there) and closes when
  // the tile is gone (the server said the resource is no longer shared).
  const shown = open === null ? null : items === null ? open : (items.find((c) => c.id === open.id) ?? null);
  const toggle = (card: ResourceCard) => void list.toggleSave(card);

  return (
    <div className="com-browse">
      <div className="com-bar">
        <SearchField
          label={kind === "explore" ? "搜尋分享的資源" : kind === "teacher" ? "搜尋這個名字分享的資源" : "搜尋我收藏的資源"}
          placeholder="用標題、連結名稱或內容搜尋"
          search={search}
        />
        {(kindSelect || kind !== "saved") && (
          <div className="com-filters">
            {kindSelect}
            {kind !== "saved" && (
              <label className="lib-sort" htmlFor={`${ids}-sort`}>
                排序
                <select className="is-small" id={`${ids}-sort`} value={sort} onChange={(e) => setSort(e.target.value as ResourceSort)}>
                  {searching && <option value="relevance">最相關</option>}
                  <option value="newest">最新</option>
                  <option value="saved">最多人收藏</option>
                </select>
              </label>
            )}
          </div>
        )}
      </div>

      <ErrorText message={list.actionError} />
      {list.error && <LoadError message={list.error} retry={list.retry} />}
      {items === null && <Loading />}
      {items !== null && (
        <p className="lib-count" role="status">
          {items.length === 0 ? "" : `共 ${list.total} 則`}
        </p>
      )}
      {items !== null && items.length === 0 && !list.error && (
        <div className="com-empty">
          {search.q !== "" ? (
            <p>沒有符合的資源。換個搜尋字看看。</p>
          ) : kind === "explore" ? (
            <p>還沒有人分享資源。按上面的「分享資源」，把你覺得好用的影片、文章或圖片分享出來。</p>
          ) : kind === "teacher" ? (
            <p>還沒有用這個名字分享的資源。</p>
          ) : (
            <p>還沒有收藏的資源。在「探索」看到喜歡的資源，按「收藏」就會放在這裡。</p>
          )}
        </div>
      )}
      {kind === "saved" && list.unavailable > 0 && (
        <p className="field-hint">有 {list.unavailable} 則收藏的資源已經取消分享，暫時看不到。</p>
      )}
      {items !== null && items.length > 0 && (
        <ul
          className="com-grid"
          aria-label={kind === "explore" ? "分享的資源" : kind === "teacher" ? "這個名字分享的資源" : "我收藏的資源"}
        >
          {items.map((card) => (
            <ResourceTile
              key={card.id}
              card={card}
              q={search.q}
              busy={list.busyId === card.id}
              onOpen={setOpen}
              onToggleSave={toggle}
            />
          ))}
        </ul>
      )}
      {items !== null && items.length < list.total && (
        <p className="lib-more">
          <button type="button" className="secondary-button" disabled={list.loadingMore} onClick={() => void list.loadMore()}>
            {list.loadingMore ? "載入中…" : "顯示更多"}
          </button>
        </p>
      )}
      {shown && (
        <ResourceDetailDialog
          card={shown}
          busy={list.busyId === shown.id}
          onClose={() => setOpen(null)}
          onToggleSave={toggle}
        />
      )}
    </div>
  );
}
