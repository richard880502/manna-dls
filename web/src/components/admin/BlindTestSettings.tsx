import { dateTime } from "../../lib/time";
import { useState } from "react";
import { api, errorMessage } from "../../api/client";
import { useLoad } from "../../lib/useLoad";
import type { BlindModelTest, BlindRoundModel, BlindTestStatus } from "../../api/types";
import { ErrorText, Loading } from "../common";
import { defaultEffort, effortLabel, effortName } from "./effort";

/** 名單上的一列：一個還沒開始比較、但已經（或還沒）測試過的模型。 */
interface Row {
  key: number;
  provider: string;
  model: string;
  effort: string;
  thinking: boolean;
  timeout_secs: number;
  weight: number;
  result?: BlindModelTest;
  testing?: boolean;
}

let nextKey = 1;

/** 後台管理 → 平台設定 → 模型盲測（#615）：一輪比較多個文字模型，每段新的備課對話隨機分到一個。 */
export function BlindTestSettings() {
  const loaded = useLoad(() => Promise.all([api.admin.getBlindTest(), api.admin.getAiModel()]));
  const status = loaded.data?.[0] ?? null;
  const ai = loaded.data?.[1] ?? null;
  const setStatus = (update: (s: BlindTestStatus | null) => BlindTestStatus | null) =>
    loaded.setData((data) => {
      if (!data) return data;
      const next = update(data[0]);
      return next ? [next, data[1]] : data;
    });
  const [rows, setRows] = useState<Row[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!status || !ai) {
    return (
      <section className="panel-card admin-settings" aria-labelledby="blind-test-heading">
        <h2 id="blind-test-heading">模型盲測</h2>
        {loaded.error ? <ErrorText message={loaded.error} /> : <Loading />}
      </section>
    );
  }

  const providers = ai.providers;
  const timeout = ai.active.timeout_secs;
  const round = status.round;
  const suggested = status.suggested;
  const label = (id: string) => providers.find((p) => p.id === id)?.label ?? id;
  const { min: weightMin, max: weightMax } = status.weight_range;
  const { min: modelsMin, max: modelsMax } = status.models_range;
  const canStart =
    !busy && rows.length >= modelsMin && rows.length <= modelsMax && rows.every((r) => r.result?.ok === true);

  function blank(provider = providers[0]?.id ?? ""): Row {
    return {
      key: nextKey++,
      provider,
      model: "",
      effort: defaultEffort(providers.find((p) => p.id === provider)),
      thinking: false,
      timeout_secs: timeout,
      weight: 1,
    };
  }

  function fillSuggested() {
    setRows(
      suggested.map((s) => ({
        key: nextKey++,
        provider: s.provider,
        model: s.model,
        effort: s.effort,
        thinking: s.thinking,
        timeout_secs: timeout,
        weight: 1,
      })),
    );
  }

  /** 改了這一列的任何設定，這一次的測試結果就不算了。 */
  function update(key: number, change: Partial<Row>) {
    setRows((list) =>
      list.map((r) => {
        if (r.key !== key) return r;
        const next: Row = { ...r, ...change };
        delete next.result;
        return next;
      }),
    );
  }

  function remove(key: number) {
    setRows((list) => list.filter((r) => r.key !== key));
  }

  async function testRow(key: number) {
    const row = rows.find((r) => r.key === key);
    if (!row || row.model.trim() === "") return;
    const provider = providers.find((p) => p.id === row.provider);
    setRows((list) => list.map((r) => (r.key === key ? { ...r, testing: true } : r)));
    setError(null);
    try {
      const result = await api.admin.testBlindModel({
        provider: row.provider,
        model: row.model.trim(),
        ...(provider?.uses_effort ? { effort: row.effort } : {}),
        ...(provider?.uses_thinking ? { thinking: row.thinking } : {}),
        timeout_secs: row.timeout_secs,
      });
      setRows((list) => list.map((r) => (r.key === key ? { ...r, testing: false, result } : r)));
    } catch (e) {
      setError(errorMessage(e));
      setRows((list) => list.map((r) => (r.key === key ? { ...r, testing: false } : r)));
    }
  }

  async function start() {
    if (!canStart) return;
    if (!window.confirm("開始後不能修改名單和比例，要修改就先結束這一輪。確定開始？")) return;
    setBusy(true);
    setError(null);
    try {
      const { round: started } = await api.admin.startBlindRound({
        models: rows.map((r) => ({ test_id: r.result?.test_id ?? 0, weight: r.weight })),
      });
      setStatus((s) => (s ? { ...s, round: started } : s));
      setRows([]);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function stopModel(roundId: number, model: BlindRoundModel) {
    if (!window.confirm("停用後，這個模型的對話改用平台預設模型，並標記為不列入比較。")) return;
    setBusy(true);
    setError(null);
    try {
      const { round: next } = await api.admin.stopBlindModel(roundId, model.id);
      setStatus((s) => (s ? { ...s, round: next } : s));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function endRound(roundId: number) {
    if (!window.confirm("結束後，所有對話的新輪次改用平台預設模型。")) return;
    setBusy(true);
    setError(null);
    try {
      await api.admin.endBlindRound(roundId);
      // An ended round is over: the card goes back to the list for the next one.
      setStatus((s) => (s ? { ...s, round: null } : s));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel-card admin-settings" aria-labelledby="blind-test-heading">
      <div className="card-heading">
        <h2 id="blind-test-heading">模型盲測</h2>
        {round ? <span className="soft-tag admin-status-tag">{round.ended_at ? "已結束" : "進行中"}</span> : null}
      </div>
      <p className="field-hint">
        開始後，每段新的備課對話會隨機分配一個模型，老師看不到模型名稱。評審（SIOP
        自我檢核、Bloom 層次檢查）與記憶一律用上面的文字模型。
      </p>

      {round ? (
        <>
          <p>
            盲測進行中，從 <strong>{dateTime(round.started_at)}</strong> 開始
          </p>
          <div className="admin-table-wrap">
            <table className="admin-table">
              <thead>
                <tr>
                  <th scope="col">模型（來源）</th>
                  <th scope="col">比例</th>
                  <th scope="col">對話數</th>
                  <th scope="col">老師數</th>
                  <th scope="col">狀態</th>
                  <th scope="col">
                    <span className="sr-only">停用</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {round.models.map((m) => (
                  <tr key={m.id}>
                    <td>
                      {m.model}（{label(m.provider)}）
                    </td>
                    <td>{m.weight}</td>
                    <td>{m.sessions}</td>
                    <td>{m.teachers}</td>
                    <td>{m.stopped_at ? "已停用" : "進行中"}</td>
                    <td>
                      {m.stopped_at || round.ended_at ? null : (
                        <button
                          className="text-link is-plain"
                          type="button"
                          disabled={busy}
                          onClick={() => void stopModel(round.id, m)}
                        >
                          停用
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <div className="button-row admin-actions">
            <button
              className="secondary-button"
              type="button"
              disabled={busy || round.ended_at !== null}
              onClick={() => void endRound(round.id)}
            >
              結束這一輪
            </button>
          </div>
        </>
      ) : (
        <>
          <ul className="admin-blind-rows">
            {rows.map((row) => {
              const provider = providers.find((p) => p.id === row.provider);
              return (
                <li key={row.key} className="admin-blind-row">
                  <div className="two-fields">
                    <div>
                      <label className="field-label" htmlFor={`blind-${row.key}-provider`}>
                        來源
                      </label>
                      <select
                        id={`blind-${row.key}-provider`}
                        value={row.provider}
                        disabled={busy}
                        onChange={(e) => {
                          const next = providers.find((p) => p.id === e.target.value);
                          update(row.key, { provider: e.target.value, model: "", effort: defaultEffort(next) });
                        }}
                      >
                        {providers.map((p) => (
                          <option key={p.id} value={p.id} disabled={!p.available}>
                            {p.label}
                            {p.available ? "" : "（尚未設定金鑰）"}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label className="field-label" htmlFor={`blind-${row.key}-model`}>
                        模型
                      </label>
                      <input
                        id={`blind-${row.key}-model`}
                        list={`blind-${row.key}-models`}
                        value={row.model}
                        disabled={busy}
                        onChange={(e) => update(row.key, { model: e.target.value })}
                        placeholder="照服務商提供的名稱輸入"
                      />
                      <datalist id={`blind-${row.key}-models`}>
                        {(provider?.models ?? []).map((m) => (
                          <option key={m} value={m}>
                            {m}
                          </option>
                        ))}
                      </datalist>
                    </div>
                  </div>
                  <div className="two-fields">
                    {provider?.uses_effort ? (
                      <div>
                        <label className="field-label" htmlFor={`blind-${row.key}-effort`}>
                          {effortName(provider)}
                        </label>
                        <select
                          id={`blind-${row.key}-effort`}
                          value={row.effort}
                          disabled={busy}
                          onChange={(e) => update(row.key, { effort: e.target.value })}
                        >
                          {provider.efforts.map((x) => (
                            <option key={x} value={x}>
                              {effortLabel(x)}
                            </option>
                          ))}
                        </select>
                      </div>
                    ) : null}
                    {provider?.uses_thinking ? (
                      <div>
                        <label className="check-row">
                          <input
                            type="checkbox"
                            checked={row.thinking}
                            disabled={busy}
                            onChange={(e) => update(row.key, { thinking: e.target.checked })}
                          />
                          推理型模型
                        </label>
                      </div>
                    ) : null}
                    <div>
                      <label className="field-label" htmlFor={`blind-${row.key}-timeout`}>
                        等待上限（秒）
                      </label>
                      <input
                        id={`blind-${row.key}-timeout`}
                        type="number"
                        min={ai.timeout_range.min}
                        max={ai.timeout_range.max}
                        value={row.timeout_secs}
                        disabled={busy}
                        onChange={(e) => update(row.key, { timeout_secs: Number(e.target.value) })}
                      />
                    </div>
                  </div>
                  <div className="two-fields">
                    <div>
                      <label className="field-label" htmlFor={`blind-${row.key}-weight`}>
                        比例
                      </label>
                      <input
                        id={`blind-${row.key}-weight`}
                        type="number"
                        min={weightMin}
                        max={weightMax}
                        value={row.weight}
                        disabled={busy}
                        onChange={(e) => update(row.key, { weight: Number(e.target.value) })}
                      />
                    </div>
                  </div>
                  <div className="button-row admin-actions">
                    <button
                      className="secondary-button"
                      type="button"
                      disabled={busy || row.testing === true || row.model.trim() === ""}
                      onClick={() => void testRow(row.key)}
                    >
                      {row.testing ? "測試中，請稍候…" : "測試"}
                    </button>
                    <button className="text-link is-plain" type="button" disabled={busy} onClick={() => remove(row.key)}>
                      移除
                    </button>
                  </div>
                  {row.result ? (
                    row.result.ok ? (
                      <p className="field-hint">通過，{(row.result.latency_ms / 1000).toFixed(1)} 秒</p>
                    ) : (
                      <p className="field-hint">沒有通過：{row.result.message}</p>
                    )
                  ) : null}
                </li>
              );
            })}
          </ul>
          <div className="button-row admin-actions">
            <button className="secondary-button" type="button" disabled={busy} onClick={fillSuggested}>
              帶入建議名單
            </button>
            <button
              className="secondary-button"
              type="button"
              disabled={busy}
              onClick={() => setRows((list) => [...list, blank()])}
            >
              新增模型
            </button>
            <button className="primary-button" type="button" disabled={!canStart} onClick={() => void start()}>
              開始盲測
            </button>
          </div>
          <p className="field-hint">
            一輪 {modelsMin}–{modelsMax} 個模型，每個都要先通過測試才能開始；比例 {weightMin}–{weightMax}
            ，比例高的模型分到比較多對話。
          </p>
        </>
      )}
      <ErrorText message={error} />
    </section>
  );
}
