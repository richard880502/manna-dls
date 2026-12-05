import { useEffect, useState, type FormEvent } from "react";
import { api } from "../../api/client";
import type { AiDailyLimit as Limit } from "../../api/types";
import { useAction } from "../../lib/useAction";
import { ErrorText, Loading, Notice } from "../common";

const MAX = 100_000;

/**
 * 每日 AI 用量上限 (docs/API.md): model calls a 教師 account may make per day. Shown only when
 * the server has the setting (an older server answers 404).
 */
export function AiDailyLimit() {
  const [limit, setLimit] = useState<Limit | null>(null);
  const [missing, setMissing] = useState(false);
  const [draft, setDraft] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const { busy, error, run } = useAction();

  useEffect(() => {
    let alive = true;
    api.admin.getAiDailyLimit()
      .then((value) => {
        if (!alive) return;
        setLimit(value);
        setDraft(String(value.limit));
      })
      .catch(() => { if (alive) setMissing(true); });
    return () => { alive = false; };
  }, []);

  if (missing) return null;
  const value = Number(draft);
  const valid = draft.trim() !== "" && Number.isInteger(value) && value >= 0 && value <= MAX;

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!valid) return;
    const result = await run(() => api.admin.saveAiDailyLimit(value), { onStart: () => setMessage(null) });
    if (!result.ok) return;
    setLimit(result.value);
    setDraft(String(result.value.limit));
    setMessage(result.value.limit === 0
      ? "已取消每日上限：教師帳號使用 AI 不再有次數限制。"
      : `已設定：每個教師帳號每天最多 ${result.value.limit} 次 AI 呼叫，下一次呼叫就生效。`);
  }

  return (
    <section className="panel-card admin-settings" aria-labelledby="ai-daily-limit-heading">
      <div className="card-heading">
        <h2 id="ai-daily-limit-heading">每日 AI 用量上限</h2>
        {limit && <span className="soft-tag">{limit.limit === 0 ? "不限制" : `每天 ${limit.limit} 次`}</span>}
      </div>
      {!limit && <Loading />}
      {limit && (
        <form onSubmit={(e) => void save(e)}>
          <p>
            開放註冊後任何人都能使用 AI 功能，所以每個「教師」帳號每天（台灣時間）能呼叫模型的次數有上限。一份學習單大約 4–8 次，備課對話一輪 1–3 次。主持人與其他工作人員角色不受限制；配圖、文字辨識不算在內。
          </p>
          <label className="field-label" htmlFor="ai-daily-limit">
            每個教師帳號每天最多幾次
          </label>
          <input
            id="ai-daily-limit"
            type="number"
            min={0}
            max={MAX}
            step={1}
            value={draft}
            disabled={busy}
            onChange={(e) => setDraft(e.target.value)}
          />
          <p className="field-hint">
            0 代表不限制；預設 {limit.default} 次。達到上限的老師會看到「今天的 AI 使用次數已達上限，明天就會恢復」，隔天自動恢復。
          </p>
          <p className="field-hint">
            {limit.reached_today === 0 ? "今天還沒有老師達到上限。" : `今天有 ${limit.reached_today} 位老師達到上限。`}
          </p>
          <div className="button-row admin-actions">
            <button className="primary-button" type="submit" disabled={busy || !valid || value === limit.limit}>
              {busy ? "儲存中…" : "儲存"}
            </button>
          </div>
          {draft.trim() !== "" && !valid && <ErrorText message={`請輸入 0 到 ${MAX} 之間的整數。`} />}
        </form>
      )}
      {message && <Notice tone="success">{message}</Notice>}
      <ErrorText message={error} />
    </section>
  );
}
