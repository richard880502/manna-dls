import { useState } from "react";
import { api } from "../../api/client";
import { useAction } from "../../lib/useAction";
import { useLoad } from "../../lib/useLoad";
import { date } from "../../lib/time";
import { ErrorText, Loading } from "../common";

type Filter = "all" | "hidden";
/** The most the server gives in one page. */
const PAGE = 60;

/**
 * 社群貼文 (主持人): every shared post, worksheets and resources, with 隱藏／恢復. A hidden post is
 * off the wall for everybody; its owner is told so in 我的分享. Shown whenever 社群 is on: hiding
 * needs only the main switch, so a worksheet hidden while 說明與資源 is off can still be restored.
 */
export function CommunityPosts() {
  const [filter, setFilter] = useState<Filter>("all");
  const hiddenOnly = filter === "hidden" ? true : undefined;
  const posts = useLoad(() => api.communityPosts({ hidden: hiddenOnly, limit: PAGE }), filter);
  const { busy, error, run } = useAction();
  const more = useAction();
  const [busyId, setBusyId] = useState<number | null>(null);
  const list = posts.data?.items ?? null;

  async function setHidden(postId: number, hidden: boolean) {
    setBusyId(postId);
    const result = await run(() => api.hideCommunityPost(postId, hidden));
    setBusyId(null);
    if (!result.ok) return;
    posts.setData((page) =>
      page === null
        ? page
        : filter === "hidden" && !hidden
          ? { ...page, items: page.items.filter((p) => p.post_id !== postId), total: Math.max(0, page.total - 1) }
          : {
              ...page,
              items: page.items.map((p) =>
                p.post_id === postId ? { ...p, hidden, hidden_at: hidden ? new Date().toISOString() : null } : p,
              ),
            },
    );
  }

  async function loadMore() {
    if (list === null) return;
    const result = await more.run(() => api.communityPosts({ hidden: hiddenOnly, limit: PAGE, offset: list.length }));
    if (!result.ok) return;
    const next = result.value;
    posts.setData((page) =>
      page === null
        ? next
        : {
            ...page,
            total: next.total,
            items: [...page.items, ...next.items.filter((p) => !page.items.some((q) => q.post_id === p.post_id))],
          },
    );
  }

  return (
    <section className="panel-card admin-settings" aria-labelledby="community-posts-heading">
      <div className="card-heading">
        <h2 id="community-posts-heading">社群貼文</h2>
      </div>
      <p>老師分享的學習單和資源。隱藏後其他老師立刻看不到，作者會在「我的分享」看到「主持人已將這則分享隱藏」；恢復後就會回到社群。</p>
      <div className="com-kinds" role="group" aria-label="篩選貼文">
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "all"} onClick={() => setFilter("all")}>
          全部
        </button>
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "hidden"} onClick={() => setFilter("hidden")}>
          已隱藏
        </button>
      </div>
      {posts.loading && <Loading />}
      <ErrorText message={posts.error ?? error ?? more.error} />
      {list !== null && list.length === 0 && (
        <p className="field-hint">{filter === "hidden" ? "沒有被隱藏的貼文。" : "還沒有人分享。"}</p>
      )}
      {list !== null && list.length > 0 && (
        <ul className="rows is-compact" aria-label="社群貼文">
          {list.map((post) => {
            const title = post.title || (post.kind === "worksheet" ? "（學習單）" : "（沒有標題）");
            return (
              <li key={post.post_id} className="admin-post-row">
                <div>
                  <p className="admin-post-title">
                    <span className="soft-tag">{post.kind === "worksheet" ? "學習單" : "資源"}</span> {title}
                  </p>
                  <p className="field-hint">
                    {post.research_id}
                    {post.name === "anonymous" && "（匿名分享）"}・
                    {post.shared_at === null ? "作者已取消分享" : `分享於 ${date(post.shared_at)}`}
                    {post.hidden && "・已隱藏"}
                  </p>
                </div>
                <button
                  type="button"
                  className="secondary-button"
                  disabled={busy || busyId === post.post_id}
                  aria-label={`${post.hidden ? "恢復" : "隱藏"}：${title}（${post.research_id}）`}
                  onClick={() => void setHidden(post.post_id, !post.hidden)}
                >
                  {post.hidden ? "恢復" : "隱藏"}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {list !== null && posts.data !== null && list.length < posts.data.total && (
        <p className="lib-more">
          <button type="button" className="secondary-button" disabled={more.busy} onClick={() => void loadMore()}>
            {more.busy ? "載入中…" : "顯示更多"}
          </button>
        </p>
      )}
    </section>
  );
}
