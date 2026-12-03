import { useState } from "react";
import { api } from "../../api/client";
import { useAction } from "../../lib/useAction";
import { useLoad } from "../../lib/useLoad";
import { date } from "../../lib/time";
import type { AdminCommunityPost, CommunityMeta, ResourceCard } from "../../api/types";
import { ErrorText, Loading } from "../common";
import { PreviewOverlay } from "../community/Preview";
import { REPORT_REASON_LABEL } from "../community/ReportDialog";
import { ResourceDetailDialog } from "../community/ResourceDetail";

type Filter = "all" | "hidden" | "reported";
const NOOP = () => {};
const NO_REPORTS = {
  reports_open: 0,
  report_reasons: { broken_link: 0, inappropriate: 0, copyright: 0 },
  last_reported_at: null,
};

/** The PI's look at a post: the same dialogs the teachers see, with nothing to press but 關閉. */
function asResource(post: AdminCommunityPost): ResourceCard {
  return {
    id: post.post_id, title: post.title, owner_name: post.research_id, shared_at: post.shared_at, saves: 0,
    is_mine: false, saved: false, excerpt: "", links: [], images: [],
  };
}
function asWorksheet(post: AdminCommunityPost): CommunityMeta {
  return {
    id: post.worksheet_id ?? 0, title: post.title, owner_name: post.research_id, shared_at: post.shared_at ?? "",
    saves: 0, remixes: 0, is_mine: false, saved: false, allow_remix: false, output: null, levels: [],
  };
}

/** Who reported a post, why, and the words they added. Only the PI reads this. */
function ReportList({ postId }: { postId: number }) {
  const reports = useLoad(() => api.communityReports(postId), postId);
  if (reports.loading) return <Loading />;
  if (reports.error) return <ErrorText message={reports.error} />;
  return (
    <ul className="admin-post-reports" aria-label="這則貼文的回報">
      {(reports.data?.items ?? []).map((r) => (
        <li key={r.id}>
          <p>
            {r.research_id}・{REPORT_REASON_LABEL[r.reason]}・{date(r.created_at)}
            {r.status === "hidden" && "・已隱藏"}
            {r.status === "dismissed" && "・不處理"}
          </p>
          {r.note !== "" && <p className="field-hint">說明：{r.note}</p>}
        </li>
      ))}
    </ul>
  );
}
/** The most the server gives in one page. */
const PAGE = 60;

/**
 * 社群貼文 (主持人): every shared post, worksheets and resources, with 隱藏／恢復. A hidden post is
 * off the wall for everybody; its owner is told so in 我的分享. Shown whenever 社群 is on: hiding
 * needs only the main switch, so a worksheet hidden while 說明與資源 is off can still be restored.
 * 「有回報」 lists the posts teachers reported (docs/COMMUNITY.md「回報」): who, why and their note,
 * 查看 opens the post as the teachers see it, 隱藏 takes it down (which closes its reports) and
 * 不處理 closes them without doing anything.
 */
export function CommunityPosts() {
  const [filter, setFilter] = useState<Filter>("all");
  const hiddenOnly = filter === "hidden" ? true : undefined;
  const reportedOnly = filter === "reported" ? true : undefined;
  const posts = useLoad(
    () => api.communityPosts({ hidden: hiddenOnly, reported: reportedOnly, limit: PAGE }),
    filter,
  );
  const [looking, setLooking] = useState<AdminCommunityPost | null>(null);
  const [reading, setReading] = useState<number | null>(null);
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
        : (filter === "hidden" && !hidden) || (filter === "reported" && hidden)
          ? { ...page, items: page.items.filter((p) => p.post_id !== postId), total: Math.max(0, page.total - 1) }
          : {
              ...page,
              // Hiding closes the post's open reports on the server.
              items: page.items.map((p) =>
                p.post_id === postId
                  ? { ...p, hidden, hidden_at: hidden ? new Date().toISOString() : null, ...(hidden ? NO_REPORTS : {}) }
                  : p,
              ),
            },
    );
  }

  async function dismiss(postId: number) {
    setBusyId(postId);
    const result = await run(() => api.dismissCommunityReports(postId));
    setBusyId(null);
    if (!result.ok) return;
    setReading(null);
    posts.setData((page) =>
      page === null
        ? page
        : filter === "reported"
          ? { ...page, items: page.items.filter((p) => p.post_id !== postId), total: Math.max(0, page.total - 1) }
          : { ...page, items: page.items.map((p) => (p.post_id === postId ? { ...p, ...NO_REPORTS } : p)) },
    );
  }

  async function loadMore() {
    if (list === null) return;
    const result = await more.run(() => api.communityPosts({ hidden: hiddenOnly, reported: reportedOnly, limit: PAGE, offset: list.length }));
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
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "reported"} onClick={() => setFilter("reported")}>
          有回報
        </button>
      </div>
      {posts.loading && <Loading />}
      <ErrorText message={posts.error ?? error ?? more.error} />
      {list !== null && list.length === 0 && (
        <p className="field-hint">{filter === "hidden" ? "沒有被隱藏的貼文。" : filter === "reported" ? "沒有等著處理的回報。" : "還沒有人分享。"}</p>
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
                  {post.reports_open > 0 && (
                    <p className="field-hint">
                      {`${post.reports_open} 則回報：${(["broken_link", "inappropriate", "copyright"] as const)
                        .filter((r) => post.report_reasons[r] > 0)
                        .map((r) => `${REPORT_REASON_LABEL[r]} ${post.report_reasons[r]}`)
                        .join("、")}`}
                      {"・"}
                      <button
                        type="button"
                        className="text-link is-plain"
                        aria-expanded={reading === post.post_id}
                        aria-label={`${reading === post.post_id ? "收起" : "看"}回報：${title}（${post.research_id}）`}
                        onClick={() => setReading(reading === post.post_id ? null : post.post_id)}
                      >
                        {reading === post.post_id ? "收起" : "看回報"}
                      </button>
                    </p>
                  )}
                </div>
                <div className="button-row">
                  {post.shared_at !== null && !post.hidden && (
                    <button
                      type="button"
                      className="text-link is-plain"
                      aria-label={`查看：${title}（${post.research_id}）`}
                      onClick={() => setLooking(post)}
                    >
                      查看
                    </button>
                  )}
                  {post.reports_open > 0 && (
                    <button
                      type="button"
                      className="secondary-button"
                      disabled={busy || busyId === post.post_id}
                      aria-label={`不處理：${title}（${post.research_id}）`}
                      onClick={() => void dismiss(post.post_id)}
                    >
                      不處理
                    </button>
                  )}
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={busy || busyId === post.post_id}
                    aria-label={`${post.hidden ? "恢復" : "隱藏"}：${title}（${post.research_id}）`}
                    onClick={() => void setHidden(post.post_id, !post.hidden)}
                  >
                    {post.hidden ? "恢復" : "隱藏"}
                  </button>
                </div>
                {post.reports_open > 0 && reading === post.post_id && <ReportList postId={post.post_id} />}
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
      {looking?.kind === "resource" && (
        <ResourceDetailDialog card={asResource(looking)} busy={false} review onClose={() => setLooking(null)} onToggleSave={NOOP} />
      )}
      {looking?.kind === "worksheet" && looking.worksheet_id !== null && (
        <PreviewOverlay card={asWorksheet(looking)} busy={false} review onClose={() => setLooking(null)} onToggleSave={NOOP} onRemix={NOOP} />
      )}
    </section>
  );
}
