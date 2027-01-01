import { useAction } from "../../lib/useAction";
import { useEffect, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { MemorySettings as Settings, MemoryIndexStatus } from "../../api/types";
import { ErrorText, Notice } from "../common";

export function MemorySettings({ refreshVersion = 0 }: { refreshVersion?: number } = {}) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [index, setIndex] = useState<MemoryIndexStatus | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const { busy, error, run } = useAction();
  useEffect(() => {
    let alive = true;
    Promise.all([api.memorySettings(), api.memoryIndex()]).then(([s, i]) => {
      if (alive) { setSettings(s); setIndex(i); setLoadError(null); }
    }).catch((e: unknown) => { if (alive) setLoadError(errorMessage(e)); });
    return () => { alive = false; };
  }, [refreshVersion]);
  const clearMessage = () => setMessage(null);

  async function toggle(next: boolean) {
    const result = await run(() => api.saveMemorySettings(next), { onStart: clearMessage });
    if (!result.ok) return;
    setSettings(result.value);
    setMessage(next ? "已開放讓學習單設計習慣影響產生結果。" : "已停止在產生時帶入學習單設計習慣。");
  }

  async function toggleWide(next: boolean) {
    if (!settings?.enabled) return;
    const result = await run(() => api.saveMemorySettings(true, next), { onStart: clearMessage });
    if (!result.ok) return;
    setSettings(result.value);
    setMessage(next ? "已放寬備課習慣偵測。" : "已恢復固定詞偵測。");
  }

  async function rebuild() {
    const result = await run(async () => {
      await api.rebuildMemoryIndex();
      return api.memoryIndex();
    }, { onStart: clearMessage });
    if (!result.ok) return;
    setIndex(result.value);
    setMessage("已排入重建，會從已確認的習慣重新建立 Graphiti 索引。");
  }

  return <section className="panel-card admin-settings" aria-labelledby="memory-settings-heading">
    <div className="card-heading">
      <h2 id="memory-settings-heading">教師長期記憶</h2>
      {settings && <span className="soft-tag">{settings.enabled ? "開啟" : "關閉"}</span>}
    </div>
    <p>預設關閉。主持人同意研究介入後再開啟；每次模型呼叫會記錄是否使用記憶與確切版本。</p>
    {settings && <label className="check-row">
      <input type="checkbox" checked={settings.enabled} disabled={busy} onChange={(e) => void toggle(e.target.checked)} />讓已確認的學習單設計習慣影響學習單與備課產生
    </label>}
    {settings && <label className="check-row">
      <input type="checkbox" checked={settings.wide_detection ?? false} disabled={busy || !settings.enabled} onChange={(e) => void toggleWide(e.target.checked)} />放寬備課習慣偵測（預設關閉，須同時開啟教師長期記憶，會增加模型呼叫）
    </label>}
    {settings && <label className="check-row">
      <input type="checkbox" checked={settings.class_memory ?? false} disabled={busy || !settings.enabled} onChange={(e) => {
        const next = e.target.checked;
        void run(() => api.set_class_memory(next), { onStart: clearMessage }).then(result => { if (result.ok) setSettings(result.value); });
      }} />允許老師確認班級與教材記憶（預設關閉）
    </label>}
    {settings && <label className="check-row">
      <input type="checkbox" checked={settings.class_memory_prep ?? false} disabled={busy || !settings.enabled} onChange={(e) => {
        const next = e.target.checked;
        void run(() => api.set_class_memory_prep(next), { onStart: clearMessage }).then(result => { if (result.ok) setSettings(result.value); });
      }} />讓已確認班級記憶影響備課（預設關閉）
    </label>}
    {index && <p>索引待同步：{index.pending}，同步失敗待重試：{index.failed}</p>}
    {settings?.graph_enabled && index?.providers_ready === false && <Notice>記憶索引需要可用的 OpenAI 相容文字模型與 embeddings，目前只使用 Postgres 的有效習慣；模型設定可用後會自動接續同步。</Notice>}
    {settings?.graph_enabled && index?.compatible === false && <Notice>記憶索引服務未就緒或介面版本不相容，目前只使用 Postgres 的有效習慣；服務恢復後會自動接續同步。</Notice>}
    {index?.sidecar && <p className="field-hint">記憶介面 v{index.sidecar.api_version}，Graphiti {index.sidecar.graphiti_version}</p>}
    {settings?.graph_enabled && <button className="secondary-button" type="button" disabled={busy} onClick={() => void rebuild()}>從正本重建記憶索引</button>}
    {settings && !settings.graph_enabled && <p className="field-hint">尚未設定 Graphiti；確認過的習慣仍可由 Postgres 完整使用。</p>}
    {message && <Notice tone="success">{message}</Notice>}<ErrorText message={error ?? loadError} />
  </section>;
}
