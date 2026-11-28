import { useEffect, useId, useState } from "react";
import { api } from "../../api/client";
import { WORKSHEET_ACTIVITY_RECORDED, type HomeStats as Stats, type HomeStatsPeriod } from "../../api/homeStats";
import { DRAFT_REVIEW_TITLE } from "../../api/draftReviews";
import { TOOL_NAME } from "../../lib/create";
import { KIND_LABEL } from "../../lib/prep";
import { ErrorText, Loading } from "../common";

const PERIODS: { id: HomeStatsPeriod; label: string }[] = [
  { id: "recent", label: "近 30 天" },
  { id: "all", label: "累計" },
];

const FEATURE_LABELS: Record<string, string> = {
  ...KIND_LABEL,
  worksheet: TOOL_NAME.worksheet,
  mimic: TOOL_NAME.mimic,
  stepwise: "逐步設計",
  draft_review: DRAFT_REVIEW_TITLE,
  block_revise: "改這一區",
  export: "匯出學習單",
};

const number = new Intl.NumberFormat("zh-TW");
const compactNumber = new Intl.NumberFormat("zh-TW", { notation: "compact", maximumFractionDigits: 1 });
const tokenCount = (value: number) => (value < 10_000 ? number : compactNumber).format(value);

function time(seconds: number): string {
  if (seconds < 60) return `${seconds} 秒`;
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  if (!hours) return `${minutes} 分鐘`;
  const remaining = minutes % 60;
  return remaining ? `${hours} 小時 ${remaining} 分` : `${hours} 小時`;
}

export function HomeStats() {
  const id = useId();
  const [period, setPeriod] = useState<HomeStatsPeriod>("recent");
  const [stats, setStats] = useState<Stats | null>(null);
  const [error, setError] = useState(false);
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    const refresh = () => setRetry((n) => n + 1);
    window.addEventListener(WORKSHEET_ACTIVITY_RECORDED, refresh);
    return () => window.removeEventListener(WORKSHEET_ACTIVITY_RECORDED, refresh);
  }, []);

  useEffect(() => {
    let mounted = true;
    void api.homeStats(period).then((value) => {
      if (mounted) {
        setStats(value);
        setError(false);
      }
    }).catch(() => {
      if (mounted) setError(true);
    });
    return () => { mounted = false; };
  }, [period, retry]);

  const tokens = (stats?.prompt_tokens ?? 0) + (stats?.completion_tokens ?? 0);
  const highest = stats?.features[0]?.count ?? 1;
  return (
    <section className="home-stats" aria-labelledby={`${id}-title`} aria-busy={!stats && !error}>
      <div className="home-stats-heading">
        <h2 id={`${id}-title`}>我的備課統計</h2>
        <div className="home-stats-period" role="group" aria-label="統計期間">
          {PERIODS.map(({ id, label }) => (
            <button key={id} type="button" aria-pressed={period === id} onClick={() => {
              if (period === id) return;
              setStats(null);
              setError(false);
              setPeriod(id);
            }}>{label}</button>
          ))}
        </div>
      </div>
      {error ? (
        <div className="button-row">
          <ErrorText message="暫時無法載入備課統計。" />
          <button type="button" className="text-link is-plain" onClick={() => {
            setError(false);
            setRetry((n) => n + 1);
          }}>重試統計</button>
        </div>
      ) : !stats ? <Loading label="讀取備課統計…" /> : (
        <>
          <div className="home-stats-content">
            <dl className="home-stats-metrics">
              <div>
                <dt>AI Token</dt>
                <dd title={number.format(tokens)}>
                  {stats.reported_calls > 0 || stats.total_calls === 0 ? tokenCount(tokens) : "—"}
                </dd>
                <dd className="home-stats-note">
                  {stats.reported_calls > 0
                    ? `輸入 ${tokenCount(stats.prompt_tokens)} · 輸出 ${tokenCount(stats.completion_tokens)}`
                    : stats.total_calls > 0 ? "目前沒有模型回報值" : "這段期間沒有 AI 呼叫"}
                </dd>
                {stats.reported_calls > 0 && stats.reported_calls < stats.total_calls && (
                  <dd className="home-stats-note">{number.format(stats.reported_calls)} / {number.format(stats.total_calls)} 次有回報</dd>
                )}
              </div>
              <div>
                <dt>學習單製作時間</dt>
                <dd>{stats.active_seconds ? time(stats.active_seconds) : "—"}</dd>
                <dd className="home-stats-note">{stats.active_seconds ? "前景操作時間" : "從開始操作學習單後累計"}</dd>
              </div>
              <div>
                <dt>已產出學習單</dt>
                <dd>{number.format(stats.worksheet_count)} <span>份</span></dd>
              </div>
            </dl>
            <div className="home-stats-features">
              <h3>常用功能</h3>
              {stats.features.length ? (
                <ol aria-label="使用次數排名">
                  {stats.features.map(({ kind, count }) => (
                    <li key={kind}>
                      <div><span>{FEATURE_LABELS[kind] ?? kind}</span><span>{number.format(count)} 次</span></div>
                      <span aria-hidden="true" className="home-stats-track"><span style={{ width: `${100 * count / highest}%` }} /></span>
                    </li>
                  ))}
                </ol>
              ) : <p className="home-stats-note">這段期間還沒有功能使用紀錄。</p>}
            </div>
          </div>
          <details className="home-stats-details">
            <summary>統計怎麼算</summary>
            <p>近 30 天以台灣時間計算。Token 合計模型回報的輸入和輸出用量。</p>
            <p>製作時間從這個功能上線起記錄，涵蓋學習單的設定、編輯與初稿檢核。切出視窗或 60 秒沒有操作時暫停，多個分頁重疊的時間只算一次。</p>
            <p>保留中的學習單依第一次產出時間計入。常用功能依已記錄的操作次數排序。</p>
          </details>
        </>
      )}
    </section>
  );
}
