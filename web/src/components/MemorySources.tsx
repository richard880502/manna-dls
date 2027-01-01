import { useLoad } from "../lib/useLoad";
import { useState } from "react";
import { get, post } from "../api/http";
import { errorMessage } from "../api/client";

interface Source { id: number; title: string; statement: string; skip: boolean }

export function MemorySources({ classId, target }: { classId: number; target: string }) {
  const root = `/classes/${classId}/memory`;
  const path = `${root}/${target}`;
  const { data: rows, setData: setRows } = useLoad(() => get<Source[]>(path), path, { optional: true });
  const [error, setError] = useState("");
  async function remove(id: number, stop: boolean) {
    try {
      if (stop) await post(root, { action: "stop", ids: [id] });
      else await post(path, { id });
      setRows(await get<Source[]>(path));
      setError("");
    } catch (e) { setError(errorMessage(e)); }
  }
  if (!rows?.length) return null;
  return <details>
    <summary>{target.startsWith("sheet") ? "學習單" : "備課"}這次參考了這個班的紀錄</summary>
    {rows.map(row => <p key={row.id}>{row.title} · {row.statement}
      <button type="button" disabled={row.skip} onClick={() => void remove(row.id, false)}>
        {row.skip ? "這段備課不再使用" : "這次不要用"}
      </button>
      <button type="button" onClick={() => void remove(row.id, true)}>停止使用</button>
    </p>)}
    <p>按「這次不要用」後，這段備課和從它產生的學習單都不再用這則紀錄。請重新產生，已完成的內容不會自動改寫。</p>
    {error && <p role="alert">{error}</p>}
  </details>;
}
