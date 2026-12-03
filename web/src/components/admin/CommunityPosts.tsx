import { useState } from "react";
import { api } from "../../api/client";
import { useAction } from "../../lib/useAction";
import { useLoad } from "../../lib/useLoad";
import { date } from "../../lib/time";
import { ErrorText, Loading } from "../common";

type Filter = "all" | "hidden";

/**
 * 社群貼文 (主持人): every shared post, worksheets and resources, with 隱藏／恢復. A hidden post is
 * off the wall for everybody; its owner is told so in 我的分享. Shown with the second switch on.
 */
export function CommunityPosts() {
  const [filter, setFilter] = useState<Filter>("all");
  const posts = useLoad(() => api.communityPosts(filter === "hidden" ? true : undefined), filter);
  const { busy, error, run } = useAction();
  const [busyId, setBusyId] = useState<number | null>(null);

  async function setHidden(postId: number, hidden: boolean) {
    setBusyId(postId);
    const result = await run(() => api.hideCommunityPost(postId, hidden));
    setBusyId(null);
    if (!result.ok) return;
    posts.setData((list) =>
      list === null
        ? list
        : filter === "hidden" && !hidden
          ? list.filter((p) => p.post_id !== postId)
          : list.map((p) => (p.post_id === postId ? { ...p, hidden } : p)),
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
      <ErrorText message={posts.error ?? error} />
      {posts.data !== null && posts.data.length === 0 && (
        <p className="field-hint">{filter === "hidden" ? "沒有被隱藏的貼文。" : "還沒有人分享。"}</p>
      )}
      {posts.data !== null && posts.data.length > 0 && (
        <ul className="rows is-compact" aria-label="社群貼文">
          {posts.data.map((post) => {
            const title = post.title || (post.kind === "worksheet" ? "（學習單）" : "（沒有標題）");
            return (
              <li key={post.post_id} className="admin-post-row">
                <div>
                  <p className="admin-post-title">
                    <span className="soft-tag">{post.kind === "worksheet" ? "學習單" : "資源"}</span> {title}
                  </p>
                  <p className="field-hint">
                    {post.research_id}・分享於 {date(post.shared_at)}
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
    </section>
  );
}
