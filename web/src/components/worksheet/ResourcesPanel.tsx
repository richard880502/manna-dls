import { useEffect, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { WorksheetResource } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { useLoad } from "../../lib/useLoad";
import { ErrorText, Loading } from "../common";
import { PostLinks } from "../community/PostText";
import { forgetResources, refreshResources, useWorksheetResources } from "./useWorksheetResources";

export interface ResourceBlockName {
  name: string;
}

/**
 * 搭配資源: community resources the teacher keeps beside this worksheet as her own reference,
 * the whole worksheet or one block. A live reference: nothing is copied into the worksheet, so it
 * is never printed, exported or shared, and it is gone when the resource is withdrawn or hidden.
 */
export function ResourcesPanel({
  worksheetId,
  blocks,
}: {
  worksheetId: number;
  blocks: ReadonlyMap<string, ResourceBlockName>;
}) {
  const { communityResourcesEnabled } = useApp();
  if (!communityResourcesEnabled) return null;
  return <Panel worksheetId={worksheetId} blocks={blocks} />;
}

function Panel({ worksheetId, blocks }: { worksheetId: number; blocks: ReadonlyMap<string, ResourceBlockName> }) {
  const { page, error } = useWorksheetResources(worksheetId);
  const [busy, setBusy] = useState<number | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  useEffect(() => {
    void refreshResources(worksheetId);
    return () => forgetResources(worksheetId);
  }, [worksheetId]);

  async function act(postId: number, call: () => Promise<unknown>) {
    setBusy(postId);
    setFailed(null);
    try {
      await call();
      await refreshResources(worksheetId);
    } catch (err) {
      setFailed(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }
  const place = (item: WorksheetResource, blockId: string) =>
    act(item.post_id, () =>
      api.worksheetResources.add(worksheetId, { post_id: item.post_id, block_id: blockId === "" ? null : blockId }),
    );
  const items = page?.items ?? [];

  return (
    <section className="ws-resources" aria-label="搭配資源">
      <h2>搭配資源</h2>
      {page?.original_links?.length ? (
        <section className="com-original-links" aria-label="原版分享的連結">
          <h3>原版分享的連結</h3>
          <PostLinks links={page.original_links} players />
        </section>
      ) : null}
      <p className="quiet-note">
        放在這份學習單旁邊的參考，只有你看得到：不會印在學習單上，也不會匯出或分享。資源被撤回或隱藏後就看不到了。
      </p>
      <ErrorText message={failed ?? error} />
      {page === null && error === null && <Loading />}
      {page !== null && !page.original_links?.length && items.length === 0 && <p className="quiet-note">還沒有放資源。</p>}
      {items.length > 0 && (
        <ul className="ws-resource-list" aria-label="搭配的資源">
          {items.map((item) => (
            <li key={item.post_id} className="ws-resource">
              <p className="ws-resource-title">{item.resource.title}</p>
              <PostLinks links={item.resource.links} />
              <div className="ws-resource-acts">
                <label>
                  放在：
                  <select
                    className="is-small"
                    aria-label={`放在：${item.resource.title}`}
                    value={item.block_id !== null && blocks.has(item.block_id) ? item.block_id : ""}
                    disabled={busy === item.post_id}
                    onChange={(e) => void place(item, e.target.value)}
                  >
                    <option value="">整份</option>
                    {[...blocks].map(([id, b]) => (
                      <option key={id} value={id}>
                        {b.name}
                      </option>
                    ))}
                  </select>
                </label>
                <button
                  type="button"
                  className="text-link is-plain"
                  disabled={busy === item.post_id}
                  onClick={() => void act(item.post_id, () => api.worksheetResources.remove(worksheetId, item.post_id))}
                >
                  移除<span className="sr-only">：{item.resource.title}</span>
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {page !== null && page.unavailable > 0 && (
        <p className="field-hint">有 {page.unavailable} 則資源已經取消分享或被隱藏，暫時看不到。</p>
      )}
      {adding ? (
        <AddFromMine
          worksheetId={worksheetId}
          taken={new Set(items.map((i) => i.post_id))}
          onAdd={(postId) => act(postId, () => api.worksheetResources.add(worksheetId, { post_id: postId }))}
          onClose={() => setAdding(false)}
          busy={busy !== null}
        />
      ) : (
        <p>
          <button type="button" className="secondary-button" onClick={() => setAdding(true)}>
            從我的收藏加入
          </button>
        </p>
      )}
    </section>
  );
}

/** My 收藏 and my own resources: pick one to put beside the worksheet. */
function AddFromMine({
  taken,
  onAdd,
  onClose,
  busy,
}: {
  worksheetId: number;
  taken: ReadonlySet<number>;
  onAdd: (postId: number) => void;
  onClose: () => void;
  busy: boolean;
}) {
  const saved = useLoad(() => api.community.resources.saved({ limit: 60 }), undefined);
  const mine = useLoad(() => api.community.resources.mine({ limit: 60 }), undefined);
  const options = [
    ...(saved.data?.items ?? []).map((r) => ({ id: r.id, title: r.title, from: "收藏" })),
    ...(mine.data?.items ?? []).map((r) => ({ id: r.id, title: r.title, from: "我的" })),
  ];
  const loading = saved.data === null && saved.error === null;
  return (
    <div className="ws-resource-add" role="group" aria-label="加入資源">
      <ErrorText message={saved.error ?? mine.error} />
      {loading && <Loading />}
      {!loading && options.length === 0 && (
        <p className="quiet-note">還沒有收藏的資源。到「社群分享」的資源頁收藏喜歡的，再回來加。</p>
      )}
      {options.length > 0 && (
        <ul className="ws-resource-list" aria-label="可以加入的資源">
          {options.map((o) => (
            <li key={`${o.from}-${o.id}`} className="ws-resource">
              <span>
                <span className="soft-tag">{o.from}</span> {o.title}
              </span>
              <button
                type="button"
                className="text-link is-plain"
                disabled={busy || taken.has(o.id)}
                onClick={() => onAdd(o.id)}
              >
                {taken.has(o.id) ? "已加入" : "加入"}
                <span className="sr-only">：{o.title}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <p>
        <button type="button" className="text-link is-plain" onClick={onClose}>
          收起
        </button>
      </p>
    </div>
  );
}

/** The resources the teacher put beside this block (the teacher's view only; never printed). */
export function BlockResources({ worksheetId, blockId }: { worksheetId: number; blockId: string }) {
  const { page } = useWorksheetResources(worksheetId);
  const here = (page?.items ?? []).filter((i) => i.block_id === blockId);
  if (here.length === 0) return null;
  return (
    <aside className="ws-block-resources" aria-label="這一區的搭配資源" lang="zh-Hant">
      <p className="ws-block-resources-head">搭配資源（只有你看得到，不會印出）</p>
      <ul>
        {here.map((i) => (
          <li key={i.post_id}>
            {i.resource.title}
            <PostLinks links={i.resource.links} />
          </li>
        ))}
      </ul>
    </aside>
  );
}
