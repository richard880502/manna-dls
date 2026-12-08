import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ResourceMine } from "../../api/types";
import { date } from "../../lib/time";
import { ConfirmDeleteDialog } from "../ConfirmDeleteDialog";
import { ErrorText, Loading } from "../common";
import { Counts } from "./Counts";
import { ownNameShown } from "./labels";
import { useApp } from "../../context/AppContext";
import { LINK_KIND_LABEL, linkText } from "./post";
import { PostPicture } from "./PostText";
import { ResourceDialog } from "./ResourceDialog";

/** 我的分享, under the worksheets: the teacher's own resources (drafts, shared, taken down by the PI). */
export function MyResources() {
  const { teacher } = useApp();
  const [items, setItems] = useState<ResourceMine[] | null>(null);
  const [total, setTotal] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState<ResourceMine | null>(null);
  const [deleting, setDeleting] = useState<ResourceMine | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const opener = useRef<HTMLElement | null>(null);

  const reload = useCallback(async () => {
    try {
      const page = await api.community.resources.mine();
      setItems(page.items);
      setTotal(page.total);
      setError(null);
    } catch (err) {
      setItems((list) => list ?? []);
      setError(errorMessage(err));
    }
  }, []);
  useEffect(() => {
    // The first read (the same as a reload after saving).
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void reload();
  }, [reload]);

  async function loadMore() {
    if (items === null) return;
    setLoadingMore(true);
    try {
      const page = await api.community.resources.mine({ offset: items.length });
      setItems((list) => [...(list ?? []), ...page.items]);
      setTotal(page.total);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoadingMore(false);
    }
  }

  async function unshare(item: ResourceMine) {
    setBusyId(item.id);
    setError(null);
    try {
      await api.community.resources.update(item.id, { shared: false });
      await reload();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  const edit = (item: ResourceMine, event: { currentTarget: HTMLElement }) => {
    opener.current = event.currentTarget;
    setEditing(item);
  };

  return (
    <section className="com-mine-resources" aria-labelledby="com-my-resources-h">
      <h2 id="com-my-resources-h" className="com-subhead">
        我的資源
      </h2>
      <ErrorText message={error} />
      {items === null && <Loading />}
      {items !== null && items.length === 0 && !error && (
        <div className="com-empty">
          <p>還沒有分享過資源。按上面的「分享資源」，把影片、文章或圖片分享給其他老師。</p>
        </div>
      )}
      {items !== null && items.length > 0 && (
        <ul className="com-rows" aria-label="我的資源">
          {items.map((item) => (
            <li key={item.id} className="com-row com-row-resource">
              <div className="com-row-cover">
                <div className="com-cover com-tint-0">
                  {item.images[0] ? (
                    <PostPicture image={item.images[0]} alt="" className="com-rcover-img" />
                  ) : (
                    <p className="com-cover-empty">資源</p>
                  )}
                </div>
              </div>
              <div className="com-row-main">
                <h3 className="com-row-title">{item.title}</h3>
                <p className="com-row-meta">
                  <span className="soft-tag">{item.shared ? "已分享" : "不公開"}</span> 修改於 {date(item.updated_at)}
                </p>
                {item.hidden && <p className="com-row-meta com-hidden">主持人已將這則分享隱藏</p>}
                {item.link && (
                  <p className="com-row-meta">
                    連到{item.link.kind === "lesson" ? "課例" : "學習單"}：{item.link.title}
                    {item.link.shown_to_others || !item.shared ? "" : "（其他老師暫時看不到）"}
                  </p>
                )}
                {item.links.length > 0 && (
                  <p className="com-row-meta">
                    {item.links.map((l) => `${LINK_KIND_LABEL[l.kind]}：${linkText(l)}`).join("、")}
                  </p>
                )}
                {item.shared && (
                  <>
                    <p className="com-row-meta">
                      名稱顯示為「{ownNameShown(item.name, teacher?.public_name)}」
                    </p>
                    <Counts saves={item.saves} />
                  </>
                )}
              </div>
              <div className="com-row-switch">
                <button type="button" className="secondary-button" onClick={(e) => edit(item, e)}>
                  編輯<span className="sr-only">：{item.title}</span>
                </button>
                {item.shared ? (
                  <button
                    type="button"
                    className="text-link is-plain"
                    disabled={busyId === item.id}
                    onClick={() => void unshare(item)}
                  >
                    取消分享<span className="sr-only">：{item.title}</span>
                  </button>
                ) : (
                  !item.hidden && (
                    <button type="button" className="text-link is-plain" onClick={(e) => edit(item, e)}>
                      分享<span className="sr-only">：{item.title}</span>
                    </button>
                  )
                )}
                <button
                  type="button"
                  className="text-link is-plain"
                  onClick={(e) => {
                    opener.current = e.currentTarget;
                    setDeleting(item);
                  }}
                >
                  刪除<span className="sr-only">：{item.title}</span>
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {items !== null && items.length < total && (
        <p className="lib-more">
          <button type="button" className="secondary-button" disabled={loadingMore} onClick={() => void loadMore()}>
            {loadingMore ? "載入中…" : "顯示更多"}
          </button>
        </p>
      )}
      {editing && (
        <ResourceDialog
          item={editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            void reload();
          }}
        />
      )}
      {deleting && (
        <ConfirmDeleteDialog
          title={`刪除「${deleting.title}」？`}
          confirmLabel="刪除這則資源"
          note="這則資源、它的圖片和別人的收藏都會一起刪掉。如果只是不想讓其他老師看到，可以改按「取消分享」。"
          returnFocus={() => opener.current}
          onClose={() => setDeleting(null)}
          remove={async () => {
            await api.community.resources.remove(deleting.id);
            setDeleting(null);
            await reload();
          }}
        />
      )}
    </section>
  );
}
