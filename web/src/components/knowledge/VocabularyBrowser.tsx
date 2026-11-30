import { useId,useState,type FormEvent } from "react";
import { api } from "../../api/client";
import type {
  VocabularyRow
} from "../../api/types";
import { ErrorText,Loading } from "../common";
import { MetaList } from "../MetaList";
import { usePaged } from "./paged";
import { ListFooter } from "./paged";
import { PAGE_SIZE } from "./knowledgeLabels";

export function VocabularyBrowser({ revision }: { revision: number }) {
  const ids = useId();
  const [draft, setDraft] = useState("");
  const [q, setQ] = useState("");
  const [level, setLevel] = useState("");
  const key = JSON.stringify([q, level, revision]);
  const { list, error, busy, more } = usePaged<VocabularyRow>(key, (offset) =>
    api.knowledge.vocabulary({ q: q || undefined, level: level || undefined, limit: PAGE_SIZE, offset }),
  );

  function onSubmit(e: FormEvent) {
    e.preventDefault();
    setQ(draft.trim());
  }

  return (
    <section className="section" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>查看詞彙表</h2>
      <form className="kb-filters" onSubmit={onSubmit} role="search" aria-label="搜尋詞彙表">
        <div className="kb-filter-wide">
          <label className="field-label" htmlFor={`${ids}-q`}>
            單字開頭
          </label>
          <div className="inline-form">
            <input
              id={`${ids}-q`}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder="例如：conserv"
              autoCapitalize="none"
              spellCheck={false}
            />
            <button type="submit" className="secondary-button">
              搜尋
            </button>
          </div>
        </div>
        <div>
          <label className="field-label" htmlFor={`${ids}-level`}>
            級別
          </label>
          <select id={`${ids}-level`} value={level} onChange={(e) => setLevel(e.target.value)}>
            <option value="">全部</option>
            {[1, 2, 3, 4, 5, 6].map((n) => (
              <option key={n} value={String(n)}>
                第 {n} 級
              </option>
            ))}
            <option value="appendix">附錄（未分級）</option>
          </select>
        </div>
      </form>
      <ErrorText message={error} />
      {!list && !error && <Loading />}
      {list && list.items.length === 0 && <p className="empty-line">沒有符合的詞。</p>}
      {list && list.items.length > 0 && (
        <>
          <ul className="rows is-compact" aria-label="詞彙">
            {list.items.map((w) => (
              <li key={`${w.word}-${w.headword}-${w.pos}-${w.kind}-${w.appendix_category}`} className="row">
                <div>
                  <h3 className="en">{w.word}</h3>
                  <MetaList
                    className="meta"
                    items={[
                      w.kind === "appendix" ? `附錄：${w.appendix_category}` : `詞條 ${w.headword}`,
                      w.kind === "appendix" ? null : w.pos,
                      w.source_page ? `第 ${w.source_page} 頁` : null,
                      w.list_version,
                    ]}
                  />
                </div>
                <p className="side">{w.level === null ? "未分級" : `第 ${w.level} 級`}</p>
              </li>
            ))}
          </ul>
          <ListFooter list={list} busy={busy} more={more} unit="個詞形" />
        </>
      )}
    </section>
  );
}
