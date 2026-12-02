import { useId, useState } from "react";
import { api } from "../../api/client";
import type {
  VocabularyRow
} from "../../api/types";
import { ErrorText,Loading } from "../common";
import { MetaList } from "../MetaList";
import { SearchField } from "../search/SearchField";
import { useSearchText } from "../search/useSearchText";
import { usePaged } from "./paged";
import { ListFooter } from "./paged";
import { PAGE_SIZE } from "./knowledgeLabels";

export function VocabularyBrowser({ revision }: { revision: number }) {
  const ids = useId();
  const search = useSearchText();
  const q = search.q;
  const [level, setLevel] = useState("");
  const key = JSON.stringify([q, level, revision]);
  const { list, error, busy, more } = usePaged<VocabularyRow>(key, (offset) =>
    api.knowledge.vocabulary({ q: q || undefined, level: level || undefined, limit: PAGE_SIZE, offset }),
  );

  return (
    <section className="section" aria-labelledby={`${ids}-heading`}>
      <h2 id={`${ids}-heading`}>查看詞彙表</h2>
      <div className="kb-filters" role="group" aria-label="篩選詞彙表">
        <div className="kb-filter-wide">
          <SearchField label="搜尋詞彙表（單字開頭）" placeholder="單字開頭，例如：conserv" search={search} />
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
      </div>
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
