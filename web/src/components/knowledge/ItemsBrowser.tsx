import { dateTime } from "../../lib/time";
import { useId,useState,type FormEvent } from "react";
import { api } from "../../api/client";
import type {
  KnowledgeItemRow
} from "../../api/types";
import { ErrorText,Loading } from "../common";
import { ITEM_TRACK_LABELS } from "../../lib/labels";
import { MetaList } from "../MetaList";
import { usePaged } from "./paged";
import { ListFooter } from "./paged";
import { CATEGORY_LABELS } from "./knowledgeLabels";
import { KIND_LABELS } from "./knowledgeLabels";
import { TRACKS } from "./knowledgeLabels";
import { PAGE_SIZE } from "./knowledgeLabels";
import { categoryLabel } from "./knowledgeLabels";

export function ItemsBrowser({ revision }: { revision: number }) {
  const ids = useId();
  const [draft, setDraft] = useState("");
  const [q, setQ] = useState("");
  const [track, setTrack] = useState("");
  const [category, setCategory] = useState("");
  const [kind, setKind] = useState("");
  const [status, setStatus] = useState<"active" | "retired" | "all">("active");
  const key = JSON.stringify([q, track, category, kind, status, revision]);
  const { list, error, busy, more } = usePaged<KnowledgeItemRow>(key, (offset) =>
    api.knowledge.items({
      q: q || undefined,
      track: track || undefined,
      category: category || undefined,
      kind: kind || undefined,
      status,
      limit: PAGE_SIZE,
      offset,
    }),
  );

  function onSubmit(e: FormEvent) {
    e.preventDefault();
    setQ(draft.trim());
  }

  return (
    <section className="section" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>查看條目</h2>
      <p className="quiet-note">只能查看。要修改條文，請更新 CSV 後重新匯入。</p>
      <form className="kb-filters" onSubmit={onSubmit} role="search" aria-label="搜尋條目">
        <div className="kb-filter-wide">
          <label className="field-label" htmlFor={`${ids}-q`}>
            代碼或文字
          </label>
          <div className="inline-form">
            <input
              id={`${ids}-q`}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder="例如：3-Ⅴ-7 或 閱讀"
            />
            <button type="submit" className="secondary-button">
              搜尋
            </button>
          </div>
        </div>
        <div>
          <label className="field-label" htmlFor={`${ids}-track`}>
            學校類型
          </label>
          <select id={`${ids}-track`} value={track} onChange={(e) => setTrack(e.target.value)}>
            <option value="">全部</option>
            {TRACKS.map((t) => (
              <option key={t} value={t}>
                {ITEM_TRACK_LABELS[t]}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="field-label" htmlFor={`${ids}-category`}>
            類別
          </label>
          <select id={`${ids}-category`} value={category} onChange={(e) => setCategory(e.target.value)}>
            <option value="">全部</option>
            {Object.entries(CATEGORY_LABELS).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="field-label" htmlFor={`${ids}-kind`}>
            學習重點
          </label>
          <select id={`${ids}-kind`} value={kind} onChange={(e) => setKind(e.target.value)}>
            <option value="">全部</option>
            {Object.entries(KIND_LABELS).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="field-label" htmlFor={`${ids}-status`}>
            狀態
          </label>
          <select
            id={`${ids}-status`}
            value={status}
            onChange={(e) => setStatus(e.target.value as "active" | "retired" | "all")}
          >
            <option value="active">使用中</option>
            <option value="retired">已停用</option>
            <option value="all">全部</option>
          </select>
        </div>
      </form>
      <ErrorText message={error} />
      {!list && !error && <Loading />}
      {list && list.items.length === 0 && <p className="empty-line">沒有符合的條目。</p>}
      {list && list.items.length > 0 && (
        <>
          <ul className="rows is-compact" aria-label="條目">
            {list.items.map((item) => (
              <li key={`${item.item_code}-${item.version}`} className="row">
                <div>
                  <h3>{item.title}</h3>
                  <p className="kb-text">{item.content}</p>
                  <MetaList
                    className="meta"
                    items={[
                      <code key="code">{item.item_code}</code>,
                      ITEM_TRACK_LABELS[item.school_track] ?? item.school_track,
                      categoryLabel(item.category),
                      `${item.source_doc ?? ""}${item.source_version ? `（${item.source_version}）` : ""}${item.source_page ? ` 第 ${item.source_page} 頁` : ""}`.trim(),
                      `第 ${item.version} 版`,
                    ]}
                  />
                </div>
                {item.retired_at && <p className="side">已停用 {dateTime(item.retired_at)}</p>}
              </li>
            ))}
          </ul>
          <ListFooter list={list} busy={busy} more={more} unit="條" />
        </>
      )}
    </section>
  );
}
