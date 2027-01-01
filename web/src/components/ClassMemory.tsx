import { useLoad } from "../lib/useLoad";
import { useState } from "react";
import { get, post } from "../api/http";
import { errorMessage } from "../api/client";

interface Row { id: number; statement: string; title: string; pending: boolean }
interface Memory { enabled: boolean; memories: Row[] }

export function ClassMemory({ classId, pendingOnly = false }: { classId: number; pendingOnly?: boolean }) {
  const path = `/classes/${classId}/memory`;
  const { data, setData } = useLoad(() => get<Memory>(path), path, { optional: true });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [skip, setSkip] = useState<number[]>([]);
  async function change(action: string, ids: number[], statement?: string) {
    setBusy(true);
    setError("");
    try {
      await post(path, { action, ids, statement });
      setData(await get<Memory>(path));
      setSkip([]);
    } catch (e) { setError(errorMessage(e)); }
    finally { setBusy(false); }
  }
  if (!data) return null;
  const { enabled, memories: rows } = data;
  // Switched off: what is stored can still be stopped or deleted, and nothing new is offered.
  if (!rows.some(r => r.pending) && (pendingOnly || (!enabled && !rows.length))) return null;
  const selected = rows.filter(r => r.pending && !skip.includes(r.id)).map(r => r.id).reverse();
  return <section className="panel-card">
    <h2>班級與教材記憶</h2>
    <fieldset disabled={busy}>
      {enabled
        ? <button type="button" onClick={() => void change("suggest", [])}>查看最近學習單的做法</button>
        : <p>這項功能目前關閉，以下做法不會使用。你仍可停止使用或刪除。</p>}
      {rows.length === 0 && <p>目前沒有可確認或已記住的做法。</p>}
      {rows.filter(row => !pendingOnly || row.pending).map(row => <div key={row.id}>
        <label>{row.pending && <input type="checkbox" checked={!skip.includes(row.id)} onChange={e =>
          setSkip(e.target.checked ? skip.filter(id => id !== row.id) : [...skip, row.id])} />}
          {row.title} · {row.statement}</label>
        {!row.pending && <>
          {enabled && <button type="button" onClick={() => {
            const text = window.prompt("確認後同步更新教材與班級預設，請勿輸入個資", row.statement);
            if (text && text !== row.statement) void change("edit", [row.id], text);
          }}>修改並記住</button>}
          <button type="button" onClick={() => void change("stop", [row.id])}>停止使用</button>
        </>}
        <button type="button" onClick={() => {
          if (window.confirm("確定永久刪除這則紀錄？")) void change("delete", [row.id]);
        }}>刪除</button>
      </div>)}
      {rows.some(r => r.pending) && <p>請在 15 分鐘內確認。未勾選的做法不會使用。
        <button type="button" disabled={!selected.length} onClick={() => void change("confirm", selected)}>全部記住（已勾選 {selected.length} 則）</button>
      </p>}
    </fieldset>
    {error && <p role="alert">{error}</p>}
  </section>;
}
