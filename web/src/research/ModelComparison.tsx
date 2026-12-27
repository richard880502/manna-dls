// The research dashboard's 模型比較 page (#617): the blind round's models side by side, the
// teachers' comments behind a model's name, and the CSV download. Every number is already
// aggregated by the API; this file only formats it.
import { useCallback, useMemo, useState } from "react";
import { research, type BlindModelStats, type BlindRoundSummary } from "./client";
import { dayOf } from "./dashboardModel";
import { LoadState, trackLabel, useLoad } from "./Dashboard";

/** The 結果種類 filter's choices; the empty value means no filter. */
const KINDS: [string, string][] = [
  ["", "全部"], ["worksheet", "學習單"], ["assessment", "評量"], ["activity", "課堂活動"], ["kit", "教學套件"],
];
/** The comparison table's columns, grouped under 使用狀況 / 回饋 / 後續行為. */
const GROUPS: { name: string; columns: string[] }[] = [
  { name: "使用狀況", columns: ["老師數", "對話數", "完成數", "失敗率", "逾時率", "等待（中位數／95%）", "token"] },
  { name: "回饋", columns: ["平均滿意度", "每位老師平均", "1–5 分布", "填答率", "原因", "有幫助／不合用"] },
  { name: "後續行為", columns: ["匯出比例", "修改次數"] },
];

const count = new Intl.NumberFormat("zh-TW");
/** A rate as a whole percentage; null (nothing to divide by) as an em dash. */
const pct = (value: number | null) => value === null ? "—" : `${Math.round(value * 100)}%`;
/** A wait in seconds, one decimal. */
const seconds = (value: number | null) => value === null ? "—" : `${value.toFixed(1)} 秒`;
/** A mean, two decimals. */
const mean = (value: number | null) => value === null ? "—" : value.toFixed(2);
/** `2026-12-18` as `12/18`, for the round's label. */
const stamp = (at: string) => dayOf(at).slice(5).replace("-", "/");
/** Which round, when it started, and whether it is still running. */
const roundLabel = (round: BlindRoundSummary, index: number) =>
  `第 ${index + 1} 輪（${stamp(round.started_at)} 起）${round.ended_at === null ? "・進行中" : ""}`;
/** The rating's reason codes (prep_turn_ratings.reasons) as the teacher saw them. */
const REASON_LABELS: Record<string, string> = {
  difficulty: "太難或太簡單", wrong_content: "內容有錯", off_text: "和課文無關",
  not_as_asked: "沒照我的要求", format: "格式不好", too_slow: "等太久",
};
const reasonLabel = (code: string) => REASON_LABELS[code] ?? code;
/** The three most chosen reasons with their counts, most chosen first. */
const reasonText = (value: Record<string, number>) => {
  const top = Object.entries(value).sort((a, b) => b[1] - a[1]).slice(0, 3);
  return top.length ? top.map(([name, how]) => `${reasonLabel(name)} ${how}`).join("、") : "—";
};
/** One model's numbers, in the order GROUPS lists the columns. */
const cells = (model: BlindModelStats): string[] => [
  count.format(model.teachers),
  count.format(model.sessions),
  count.format(model.done),
  pct(model.failed_rate),
  pct(model.timeout_rate),
  `${seconds(model.wait_median_secs)}／${seconds(model.wait_p95_secs)}`,
  count.format(model.tokens),
  `${mean(model.score_mean)}（${count.format(model.ratings)} 筆、${count.format(model.rated_teachers)} 位老師）`,
  mean(model.score_teacher_mean),
  model.score_counts.map((how) => count.format(how)).join("／"),
  pct(model.answer_rate),
  reasonText(model.reasons),
  `${count.format(model.thumbs_up)}／${count.format(model.thumbs_down)}`,
  pct(model.export_rate),
  mean(model.edits_per_result),
];

export function ModelComparison({ token, reauthenticate, openWorksheet }: {
  token: string;
  reauthenticate: () => void;
  openWorksheet: (worksheet: number) => void;
}) {
  const [roundId, setRoundId] = useState<number | null>(null);
  const [resultKind, setResultKind] = useState("");
  const [schoolTrack, setSchoolTrack] = useState("");
  const [includeStaff, setIncludeStaff] = useState(false);
  const [withComments, setWithComments] = useState(false);
  const [openModel, setOpenModel] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [downloadError, setDownloadError] = useState<string | null>(null);

  const roundsLoad = useCallback((signal: AbortSignal) => research.blindRounds(token, signal), [token]);
  const rounds = useLoad(roundsLoad, reauthenticate);
  const list = rounds.value ?? [];
  const current = list.find((item) => item.id === roundId)?.id ?? list[0]?.id ?? null;

  const filters = useMemo(() => ({
    result_kind: resultKind === "" ? null : resultKind,
    school_track: schoolTrack === "" ? null : schoolTrack,
    include_staff: includeStaff,
  }), [resultKind, schoolTrack, includeStaff]);

  const compareLoad = useCallback((signal: AbortSignal) => current === null ? Promise.resolve(null)
    : research.blindCompare(token, current, filters, signal), [token, current, filters]);
  const compare = useLoad(compareLoad, reauthenticate);
  const data = compare.value;
  // The API lists the round's school types without the type filter, so the choices stay put.
  const tracks = data?.tracks ?? (schoolTrack === "" ? [] : [schoolTrack]);

  const commentsLoad = useCallback((signal: AbortSignal) => current === null || openModel === null
    ? Promise.resolve(null) : research.blindComments(token, current, openModel, filters, signal),
  [token, current, openModel, filters]);
  const comments = useLoad(commentsLoad, reauthenticate);
  const commentList = comments.value;

  const download = useCallback(() => {
    if (current === null) return;
    setSaving(true);
    setDownloadError(null);
    void research.blindExport(token, current, filters, withComments)
      .catch(() => setDownloadError("CSV 沒有下載成功，請再試一次。"))
      .finally(() => setSaving(false));
  }, [token, current, filters, withComments]);

  return (
    <section className="research-panel research-models">
      <h2>模型比較</h2>
      {rounds.error || !rounds.value ? <LoadState error={rounds.error} retry={rounds.retry} /> : !list.length ? (
        <p className="research-muted">目前沒有盲測輪次。</p>
      ) : (
        <>
          <div className="research-controls">
            <span className="research-field">
              <label htmlFor="blind-round">盲測輪次</label>
              <select id="blind-round" value={current ?? ""}
                onChange={(event) => { setRoundId(Number(event.target.value)); setOpenModel(null); }}>
                {list.map((item, index) => <option key={item.id} value={item.id}>{roundLabel(item, index)}</option>)}
              </select>
            </span>
            <span className="research-field">
              <label htmlFor="blind-kind">結果種類</label>
              <select id="blind-kind" value={resultKind}
                onChange={(event) => { setResultKind(event.target.value); setOpenModel(null); }}>
                {KINDS.map(([value, text]) => <option key={value} value={value}>{text}</option>)}
              </select>
            </span>
            <span className="research-field">
              <label htmlFor="blind-track">學校類型</label>
              <select id="blind-track" value={schoolTrack}
                onChange={(event) => { setSchoolTrack(event.target.value); setOpenModel(null); }}>
                <option value="">全部</option>
                {tracks.map((item) => <option key={item} value={item}>{trackLabel(item)}</option>)}
              </select>
            </span>
            <label className="research-check">
              <input type="checkbox" checked={includeStaff}
                onChange={(event) => { setIncludeStaff(event.target.checked); setOpenModel(null); }} />
              包含主持人與工作人員
            </label>
          </div>
          {compare.error || !data ? <LoadState error={compare.error} retry={compare.retry} /> : (
            <>
              <div className="research-table-wrap">
                <table className="research-table">
                  <caption className="research-sr">各模型的比較；點模型名稱看老師留言</caption>
                  <thead>
                    <tr>
                      <th scope="col" rowSpan={2}>模型</th>
                      {GROUPS.map((group) => (
                        <th key={group.name} scope="colgroup" colSpan={group.columns.length}>{group.name}</th>
                      ))}
                    </tr>
                    <tr>
                      {GROUPS.flatMap((group) => group.columns.map((column) => (
                        <th key={column} scope="col">{column}</th>
                      )))}
                    </tr>
                  </thead>
                  <tbody>
                    {data.models.map((model) => (
                      <tr key={model.model_id}>
                        <th scope="row">
                          <button type="button" className="research-link" onClick={() => setOpenModel(model.model_id)}>
                            {model.model}
                          </button>
                          {!model.enough && <span className="research-muted">資料還不夠比較</span>}
                          {model.mismatched > 0 && (
                            <span className="research-muted">有 {model.mismatched} 筆結果實際使用的模型和分配的不同</span>
                          )}
                        </th>
                        {cells(model).map((text, index) => <td key={index}>{text}</td>)}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              {!data.models.length && <p className="research-muted">這一輪沒有可比較的模型。</p>}
              {openModel !== null && (
                <section className="research-comments" aria-label="老師留言">
                  <h3>老師留言</h3>
                  {comments.error || commentList === null ? <LoadState error={comments.error} retry={comments.retry} />
                    : !commentList.length ? <p className="research-muted">這個模型沒有老師留言。</p>
                    : (
                      <div className="research-table-wrap">
                        <table className="research-table">
                          <caption className="research-sr">留言；點學習單紀錄看製作歷程</caption>
                          <thead>
                            <tr>
                              <th scope="col">研究代號</th><th scope="col">滿意度</th><th scope="col">原因</th>
                              <th scope="col">留言</th><th scope="col">學習單</th>
                            </tr>
                          </thead>
                          <tbody>
                            {commentList.map((item) => {
                              const worksheet = item.worksheet_id;
                              return (
                                <tr key={item.turn_id}>
                                  <th scope="row">{item.research_id}</th>
                                  <td className="is-number">{item.score}</td>
                                  <td>{item.reasons.map(reasonLabel).join("、")}</td>
                                  <td>{item.comment}</td>
                                  <td>
                                    {worksheet === null ? "—" : (
                                      <button type="button" className="research-link"
                                        onClick={() => openWorksheet(worksheet)}>學習單紀錄</button>
                                    )}
                                  </td>
                                </tr>
                              );
                            })}
                          </tbody>
                        </table>
                      </div>
                    )}
                </section>
              )}
              <div className="research-controls">
                <label className="research-check">
                  <input type="checkbox" checked={withComments}
                    onChange={(event) => setWithComments(event.target.checked)} />
                  包含老師留言（可能含個資）
                </label>
                <button type="button" disabled={saving} onClick={download}>下載 CSV</button>
                {(data.not_exported ?? 0) > 0 && (
                  <span className="research-muted">
                    CSV 不含 {count.format(data.not_exported ?? 0)} 筆：老師沒有同意研究使用，或還沒有回答。
                  </span>
                )}
              </div>
              {downloadError && <p className="research-error" role="alert">{downloadError}</p>}
              <p className="research-muted">預設不計入主持人與工作人員帳號、後台測試呼叫，以及標記為不列入比較的輪次。門檻是先訂的顯示標準，達到不代表有統計顯著。</p>
            </>
          )}
        </>
      )}
    </section>
  );
}
