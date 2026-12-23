import { useId, useState, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router";
import type { CommunityCard, CommunityMeta, CommunitySort } from "../../api/types";
import { LEVEL_LABEL } from "../../lib/worksheet";
import { ErrorText, LoadError, Loading } from "../common";
import { SearchField } from "../search/SearchField";
import { useSearchText } from "../search/useSearchText";
import { useSearchSort } from "../search/useSearchSort";
import { Card } from "./Card";
import { OUTPUT_LABEL } from "../../lib/bloom";
import { PreviewOverlay } from "./Preview";
import { RemixOfferDialog } from "./RemixOfferDialog";
import { useCardActions } from "./useCardActions";
import { useCommunityList, type CommunityListKind } from "./useCommunityList";

function sharedFrom(state: unknown): CommunityMeta | null {
  const open = (state as { open?: unknown } | null)?.open;
  return typeof open === "object" && open !== null && typeof (open as { id?: unknown }).id === "number" ? (open as CommunityMeta) : null;
}

/**
 * 探索 (every shared worksheet, with search, sort and the filters the worksheet data has),
 * 我的收藏 (what the teacher saved; no sort, saved newest first) and a card's worksheets (#313:
 * `teacher` is the card's key; searched and sorted like 探索). Same tiles and preview.
 */
export function BrowseTab({
  kind,
  teacher = "",
  kindSelect,
}: {
  kind: CommunityListKind;
  teacher?: string;
  /** 內容 (學習單／資源), given by the community page while resources are on; first in the filter row. */
  kindSelect?: ReactNode;
}) {
  const ids = useId();
  const search = useSearchText();
  const [sort, setSort, searching] = useSearchSort<CommunitySort>(search.q, "newest");
  const [output, setOutput] = useState("");
  const [level, setLevel] = useState("");
  const list = useCommunityList(
    kind,
    {
      q: search.q || undefined,
      sort: kind === "saved" ? undefined : sort,
      output: output || undefined,
      level: level || undefined,
    },
    teacher,
  );
  const sortable = kind !== "saved";
  const location = useLocation();
  const navigate = useNavigate();
  // 社群動態 on the home page hands over the share it shows; history state is untyped, so check its shape.
  const [open, setOpen] = useState<CommunityMeta | null>(() => (kind === "explore" ? sharedFrom(location.state) : null));
  // Opened to pick blocks from a tile (只挑幾個大題, or 挑大題 on one's own): the preview goes to its picker.
  const [picking, setPicking] = useState(false);
  const show = (card: CommunityMeta, pick: boolean) => {
    setPicking(pick);
    setOpen(card);
  };
  const closePreview = () => {
    setOpen(null);
    // A reload must not open it again.
    if (location.state != null) void navigate({ pathname: ".", search: location.search }, { replace: true, state: null });
  };
  const actions = useCardActions((id, change) => {
    list.patch(id, change);
    setOpen((o) => (o === null || o.id !== id ? o : change === null ? null : { ...o, ...change }));
  });
  const narrowed = search.q !== "" || output !== "" || level !== "";
  const items = list.items;

  return (
    <div className="com-browse">
      <div className="com-bar">
        <SearchField
          label={kind === "explore" ? "搜尋分享的學習單" : kind === "teacher" ? "搜尋這個名字分享的學習單" : "搜尋我的收藏"}
          placeholder="用標題搜尋"
          search={search}
        />
        <div className="com-filters">
          {kindSelect}
          {sortable && (
            <label className="lib-sort" htmlFor={`${ids}-sort`}>
              排序
              <select className="is-small" id={`${ids}-sort`} value={sort} onChange={(e) => setSort(e.target.value as CommunitySort)}>
                {searching && <option value="relevance">最相關</option>}
                <option value="newest">最新</option>
                <option value="remixed">最多人改編</option>
                <option value="saved">最多人收藏</option>
              </select>
            </label>
          )}
          <label className="lib-sort" htmlFor={`${ids}-output`}>
            類型
            <select className="is-small" id={`${ids}-output`} value={output} onChange={(e) => setOutput(e.target.value)}>
              <option value="">全部</option>
              {Object.entries(OUTPUT_LABEL).map(([key, label]) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          <label className="lib-sort" htmlFor={`${ids}-level`}>
            版本
            <select className="is-small" id={`${ids}-level`} value={level} onChange={(e) => setLevel(e.target.value)}>
              <option value="">全部</option>
              {Object.entries(LEVEL_LABEL).map(([key, label]) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>

      <ErrorText message={actions.error} />
      {list.error && <LoadError message={list.error} retry={list.retry} />}
      {items === null && <Loading />}
      {items !== null && (
        <p className="lib-count" role="status">
          {items.length === 0 ? "" : `共 ${list.total} 份`}
        </p>
      )}
      {items !== null && items.length === 0 && !list.error && (
        <div className="com-empty">
          {narrowed ? (
            <p>沒有符合的學習單。換個搜尋字或篩選看看。</p>
          ) : kind === "explore" ? (
            <p>還沒有人分享學習單。到「我的分享」把你的學習單分享出來，就會出現在這裡。</p>
          ) : kind === "teacher" ? (
            <p>還沒有用這個名字分享的學習單。</p>
          ) : (
            <p>還沒有收藏。在「探索」看到喜歡的學習單，按「收藏」就會放在這裡。</p>
          )}
        </div>
      )}
      {kind === "saved" && list.unavailable > 0 && (
        <p className="field-hint">有 {list.unavailable} 份收藏的學習單已經取消分享，暫時看不到。</p>
      )}
      {items !== null && items.length > 0 && (
        <ul
          className="com-grid"
          aria-label={kind === "explore" ? "分享的學習單" : kind === "teacher" ? "這個名字分享的學習單" : "我的收藏"}
        >
          {items.map((card: CommunityCard) => (
            <Card
              key={card.id}
              card={card}
              q={search.q}
              busy={actions.busyId === card.id}
              onOpen={(c) => show(c, false)}
              onPick={(c) => show(c, true)}
              onToggleSave={(c) => void actions.toggleSave(c)}
              onRemix={(c) => void actions.remix(c)}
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
      {open && (
        <PreviewOverlay
          card={open}
          pick={picking}
          busy={actions.busyId === open.id}
          onClose={closePreview}
          onToggleSave={(c) => void actions.toggleSave(c)}
          onRemix={(c) => void actions.remix(c)}
          onSticker={(c, s) => void actions.sticker(c, s)}
        />
      )}
      <RemixOfferDialog actions={actions} />
    </div>
  );
}
