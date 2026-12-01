import { dateTime } from "../../lib/time";
import type {
  KnowledgeSummary
} from "../../api/types";
import { ErrorText,Loading } from "../common";
import { ITEM_TRACK_LABELS } from "../../lib/labels";
import { MetaList } from "../MetaList";
import { DemoRow } from "./DemoRow";
import { TRACKS } from "./knowledgeLabels";
import { categoryLabel } from "./knowledgeLabels";
import { count } from "./knowledgeLabels";

export function StatusSection({
  summary,
  error,
  onChanged,
}: {
  summary: KnowledgeSummary | null;
  error: string | null;
  onChanged: () => void;
}) {
  if (!summary) {
    return (
      <section className="section" aria-labelledby="kb-status-heading">
        <h2 id="kb-status-heading">目前內容</h2>
        {error ? <ErrorText message={error} /> : <Loading />}
      </section>
    );
  }
  const real = summary.knowledge.groups.filter((g) => !g.demo);
  const curriculum = real.filter((g) => g.category === "curriculum");
  const sum = (groups: { count: number }[]) => groups.reduce((n, g) => n + g.count, 0);
  const byTrack = TRACKS.map((t) => ({ track: t, n: sum(curriculum.filter((g) => g.school_track === t)) })).filter(
    (x) => x.n > 0,
  );
  const others = real.filter((g) => g.category !== "curriculum");
  const otherCategories = [...new Set(others.map((g) => g.category))];
  const levels = summary.vocabulary.groups.filter((g) => g.level !== null);
  const appendix = sum(
    summary.vocabulary.groups.filter((g) => g.level === null).map((g) => ({ count: g.forms })),
  );
  const versions = [...new Set(summary.vocabulary.groups.map((g) => g.list_version))];

  return (
    <section className="section" aria-labelledby="kb-status-heading">
      <h2 id="kb-status-heading">目前內容</h2>
      <ErrorText message={error} />
      <ul className="rows is-compact" aria-label="目前內容">
        <li className="row">
          <div>
            <h3>課綱條目</h3>
            <MetaList
              className="meta"
              items={
                curriculum.length === 0
                  ? ["還沒有匯入課綱條目。"]
                  : byTrack.map((x) => `${ITEM_TRACK_LABELS[x.track]} ${count(x.n)} 條`)
              }
            />
          </div>
          <p className="side">{count(sum(curriculum))} 條</p>
        </li>
        {others.length > 0 && (
          <li className="row">
            <div>
              <h3>其他條目</h3>
              <MetaList
                className="meta"
                items={otherCategories.map(
                  (c) => `${categoryLabel(c)} ${count(sum(others.filter((g) => g.category === c)))} 條`,
                )}
              />
            </div>
            <p className="side">{count(sum(others))} 條</p>
          </li>
        )}
        <li className="row">
          <div>
            <h3>詞彙表</h3>
            <MetaList
              className="meta"
              items={
                summary.vocabulary.active_forms === 0
                  ? ["還沒有匯入詞彙表；匯入後教師才能分析詞彙級別。"]
                  : [
                      `${versions.join("、")}：${levels.map((g) => `第 ${g.level} 級 ${count(g.entries)} 詞條`).join("、")}`,
                      appendix > 0 ? `附錄 ${count(appendix)} 詞` : null,
                    ]
              }
            />
          </div>
          <p className="side">{count(summary.vocabulary.active_forms)} 個詞形</p>
        </li>
        <DemoRow summary={summary} onChanged={onChanged} />
      </ul>

      {summary.recent_batches.length > 0 && (
        <>
          <h3 className="kb-subhead">最近的匯入</h3>
          <ul className="rows is-compact" aria-label="最近的匯入">
            {summary.recent_batches.map((b) => (
              <li key={b.id} className="row">
                <div>
                  <p>
                    {b.kind === "vocabulary" ? "詞彙表" : "課綱與知識庫條目"}：新增 {count(b.inserted)}、更新{" "}
                    {count(b.updated)}、不變 {count(b.unchanged)}
                  </p>
                  <MetaList
                    className="meta"
                    items={[
                      dateTime(b.created_at),
                      b.imported_by ?? "（帳號已移除）",
                      <>
                        檔案 SHA-256 <code className="sha">{b.file_sha256}</code>
                      </>,
                    ]}
                  />
                </div>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

/** The seeded demo items: retired only when someone asks, after seeing what that leaves. */
