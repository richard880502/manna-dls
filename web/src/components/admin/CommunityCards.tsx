import { useState } from "react";
import { api } from "../../api/client";
import { useAction } from "../../lib/useAction";
import { useLoad } from "../../lib/useLoad";
import { date } from "../../lib/time";
import type { AdminCommunityCard, AdminCommunityCardReport } from "../../api/types";
import { ErrorText, Loading } from "../common";
import { Avatar } from "../avatar/Avatar";

type Filter = "all" | "shown" | "hidden" | "reported";

/** The most the server gives in one page. */
const PAGE = 60;

const REPORT_STATUS_LABEL: Record<AdminCommunityCardReport["status"], string> = {
  open: "未處理",
  hidden: "已隱藏",
  dismissed: "不處理",
};

/** How a card is named in a row or a button label: the research id, plus her 公開名稱. */
function cardLabel(card: AdminCommunityCard): string {
  return card.name === null ? card.research_id : `${card.research_id}・${card.name}`;
}

/** What everybody can read on the card, in the order the card lists it. Empty means nothing is public. */
function publicLines(card: AdminCommunityCard): string[] {
  const lines: string[] = [];
  if (card.intro !== null && card.intro !== "") lines.push(`介紹：${card.intro}`);
  if (card.stage !== null && card.stage !== "") lines.push(`任教學段：${card.stage}`);
  if (card.subject !== null && card.subject !== "") lines.push(`科目：${card.subject}`);
  if (card.years !== null && card.years !== "") lines.push(`年資：${card.years}`);
  if (card.tags.length > 0) lines.push(`關鍵字：${card.tags.join("、")}`);
  return lines;
}

/** Who reported a card and what they wrote. Only the PI reads this, so it stays folded until asked. */
function CardReports({ card }: { card: AdminCommunityCard }) {
  return (
    <details className="admin-card-reports">
      <summary>{`未處理回報 ${card.reports_open} 則`}</summary>
      <ul className="admin-post-reports" aria-label={`這張名片的回報：${cardLabel(card)}`}>
        {card.reports.map((r) => (
          <li key={r.id}>
            <p>
              {r.research_id}・{date(r.created_at)}・{REPORT_STATUS_LABEL[r.status]}
            </p>
            <p className="field-hint">{r.note === "" ? "（沒有補充說明）" : `說明：${r.note}`}</p>
          </li>
        ))}
      </ul>
    </details>
  );
}

/**
 * 社群名片 (主持人): the cards that carry personal info or an uploaded 大頭貼. 隱藏 takes those
 * off the card but keeps the card and its works, and the teacher's own edits do not undo it, so the
 * row must show what the server says — every action re-reads the rows instead of patching them here.
 * 「有回報」 lists the cards teachers reported; 不處理 closes those reports without touching the card.
 */
export function CommunityCards() {
  const [filter, setFilter] = useState<Filter>("all");
  const hidden = filter === "hidden" ? true : filter === "shown" ? false : undefined;
  const reported = filter === "reported" ? true : undefined;
  const cards = useLoad(() => api.communityCards({ hidden, reported, limit: PAGE }), filter);
  const { busy, error, run } = useAction();
  const more = useAction();
  const refresh = useAction();
  const [busyId, setBusyId] = useState<string | null>(null);
  const list = cards.data?.items ?? null;

  /** Re-read every row on screen, not just page one, so 顯示更多 stays open after an action. */
  async function reload() {
    const shown = list?.length ?? PAGE;
    const result = await refresh.run(() => api.communityCards({ hidden, reported, limit: shown }));
    if (result.ok) cards.setData(result.value);
  }

  async function setHidden(card: AdminCommunityCard) {
    setBusyId(card.key);
    const result = await run(() => api.setCommunityCardHidden(card.key, !card.hidden));
    setBusyId(null);
    if (!result.ok) return;
    await reload();
  }

  async function dismiss(card: AdminCommunityCard) {
    setBusyId(card.key);
    const result = await run(() => api.dismissCommunityCardReports(card.key));
    setBusyId(null);
    if (!result.ok) return;
    await reload();
  }

  async function loadMore() {
    if (list === null) return;
    const result = await more.run(() =>
      api.communityCards({ hidden, reported, limit: PAGE, offset: list.length }),
    );
    if (!result.ok) return;
    const next = result.value;
    cards.setData((page) =>
      page === null
        ? next
        : {
            ...page,
            total: next.total,
            items: [...page.items, ...next.items.filter((c) => !page.items.some((q) => q.key === c.key))],
          },
    );
  }

  const empty =
    filter === "hidden"
      ? "沒有被隱藏的名片。"
      : filter === "shown"
        ? "沒有顯示中的名片。"
        : filter === "reported"
          ? "沒有等著處理的回報。"
          : "還沒有公開個人資訊或大頭貼的名片。";

  return (
    <section className="panel-card admin-settings" aria-labelledby="community-cards-heading">
      <div className="card-heading">
        <h2 id="community-cards-heading">社群名片</h2>
      </div>
      <p>
        老師在名片上公開的個人資訊和上傳的大頭貼。隱藏只拿掉個人資訊和大頭貼，名片上的作品照常顯示；老師自己改內容也不會解除隱藏。
      </p>
      <div className="com-kinds" role="group" aria-label="篩選名片">
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "all"} onClick={() => setFilter("all")}>
          全部
        </button>
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "shown"} onClick={() => setFilter("shown")}>
          顯示中
        </button>
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "hidden"} onClick={() => setFilter("hidden")}>
          已隱藏
        </button>
        <button type="button" className="chip lib-filter is-small" aria-pressed={filter === "reported"} onClick={() => setFilter("reported")}>
          有回報
        </button>
      </div>
      {cards.loading && <Loading />}
      <ErrorText message={cards.error ?? error ?? more.error ?? refresh.error} />
      {list !== null && list.length === 0 && <p className="field-hint">{empty}</p>}
      {list !== null && list.length > 0 && (
        <ul className="rows is-compact" aria-label="社群名片">
          {list.map((card) => {
            const lines = publicLines(card);
            const label = cardLabel(card);
            return (
              <li key={card.key} className="admin-post-row">
                <div>
                  <p className="admin-post-title">
                    <Avatar
                      name={card.name ?? card.research_id}
                      avatar={card.avatar}
                      source={{ kind: "card", key: card.key }}
                      size="sm"
                      className="owner-avatar"
                    />
                    {label}
                    {card.hidden && <span className="soft-tag">已隱藏</span>}
                  </p>
                  <p className="field-hint">{lines.length === 0 ? "（目前沒有公開的資訊）" : lines.join("・")}</p>
                  {card.reports_open > 0 && <CardReports card={card} />}
                </div>
                <div className="button-row">
                  {card.reports_open > 0 && (
                    <button
                      type="button"
                      className="secondary-button"
                      disabled={busy || refresh.busy || busyId === card.key}
                      aria-label={`不處理：${label} 的回報`}
                      onClick={() => void dismiss(card)}
                    >
                      不處理
                    </button>
                  )}
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={busy || refresh.busy || busyId === card.key}
                    aria-label={`${card.hidden ? "恢復顯示" : "隱藏個人資訊"}：${label} 的名片`}
                    onClick={() => void setHidden(card)}
                  >
                    {card.hidden ? "恢復顯示" : "隱藏個人資訊"}
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      )}
      {list !== null && cards.data !== null && list.length < cards.data.total && (
        <p className="lib-more">
          <button
            type="button"
            className="secondary-button"
            disabled={more.busy || refresh.busy}
            onClick={() => void loadMore()}
          >
            {more.busy ? "載入中…" : "顯示更多"}
          </button>
        </p>
      )}
    </section>
  );
}
