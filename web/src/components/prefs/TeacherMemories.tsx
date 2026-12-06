import { dateTime } from "../../lib/time";
import { useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { MemoryScopeCode, TeacherMemory } from "../../api/types";
import { ErrorText, Loading, Notice } from "../common";
import { matchesAll } from "../../lib/search";
import { Dialog } from "../Dialog";
import { MemorySuggestionCards } from "../memory/MemorySuggestions";
import type { Habits } from "./useHabits";

const DEFAULT_MAX = 100;
/** The search box shows once there are this many habits (#285: with one or two it is only noise). */
export const HABIT_SEARCH_FROM = 6;
const DEFAULT_SCOPES: { code: MemoryScopeCode; name: string }[] = [
  { code: "content", name: "題目內容" },
  { code: "format", name: "題型與作答方式" },
  { code: "layout", name: "版面與格式" },
  { code: "language", name: "語言與用字" },
  { code: "scaffold", name: "鷹架與支持" },
  { code: "workflow", name: "備課活動與流程" },
  { code: "all", name: "全部" },
];
const CLOSED_GROUP = "固定類型（選項數、說明語言等）";

/**
 * 我的學習單設計習慣 (#283): what the teacher always does when making a worksheet. One word for
 * the thing (習慣) and three steps: Manna 整理 the words into one sentence, the teacher 確認s it,
 * and 「儲存我的偏好」 at the bottom of the page remembers it together with P1–P5 (#285).
 * 停用 an old habit is its own confirmed action and happens at once.
 */
export function TeacherMemories({ habits, saving = false }: { habits: Habits; saving?: boolean }) {
  const { data, draft, candidate, queued } = habits;
  const [working, setWorking] = useState(false);
  const [organising, setOrganising] = useState(false);
  const [removing, setRemoving] = useState<TeacherMemory | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  const busy = saving || working;

  async function run(action: () => Promise<void>) {
    setWorking(true);
    setError(null);
    setMessage(null);
    try {
      await action();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setWorking(false);
    }
  }

  async function organise() {
    setOrganising(true);
    await run(habits.organise);
    setOrganising(false);
  }

  async function remove() {
    if (!removing) return;
    const id = removing.id;
    await run(async () => {
      await api.removeMemory(id);
      const affected = habits.dropReplacing(id);
      setRemoving(null);
      await habits.reload();
      setMessage(affected > 0 ? "已停用這個習慣。原本要取代它的句子要重新整理一次。" : "已停用這個習慣。");
    });
  }

  const max = data?.max_active ?? DEFAULT_MAX;
  const active = data?.memories.filter((m) => !m.invalid_at) ?? [];
  const needle = active.length >= HABIT_SEARCH_FROM ? search.trim() : "";
  const matching = needle ? active.filter((m) => matchesAll([m.statement], needle)) : active;
  // 固定類型 first, then the free-form habits by where they apply.
  const groups: { name: string; items: TeacherMemory[] }[] = [
    { name: CLOSED_GROUP, items: matching.filter((m) => !m.scope) },
    ...(data?.scopes ?? DEFAULT_SCOPES).map((sc) => ({ name: sc.name, items: matching.filter((m) => m.scope === sc.code) })),
  ].filter((g) => g.items.length > 0);
  const history = data?.memories.filter((m) => m.invalid_at) ?? [];
  const replacedText = (c: { replaces_id: number | null; replaces_statement?: string | null }) =>
    data?.memories.find((m) => m.id === c.replaces_id)?.statement ?? c.replaces_statement ?? null;
  const replaced = candidate ? replacedText(candidate) : null;

  return (
    <section className="prefs-panel teacher-memories" aria-labelledby="memories-heading">
      <h2 id="memories-heading">我的學習單設計習慣</h2>
      <p className="prefs-panel-lead">把你做學習單時常用的做法告訴 Manna，之後產生學習單時會自動照著做。</p>
      {data && !data.enabled && (
        <Notice>主持人還沒開啟這項功能：現在可以先新增、整理習慣，開啟後產生學習單時才會照著做。</Notice>
      )}
      {!data && !habits.loadError && <Loading />}
      {data && (
        <>
          <h3 className="memory-add-heading">
            <label htmlFor="memory-draft">新增一個習慣</label>
          </h3>
          <textarea
            id="memory-draft"
            ref={field}
            value={draft}
            maxLength={1000}
            rows={2}
            disabled={busy}
            placeholder="例如「選擇題都用三個選項」「每份學習單最後加一題反思」"
            onChange={(e) => {
              habits.setDraft(e.target.value);
              setMessage(null);
            }}
          />
          <div className="memory-add-row">
            <button
              type="button"
              className="secondary-button"
              disabled={busy || !draft.trim() || candidate !== null}
              onClick={() => void organise()}
            >
              {organising ? "Manna 整理中…" : "整理後讓我確認"}
            </button>
            <p className="field-hint">Manna 會把你的話整理成一句習慣；你確認後，按最下面的「儲存我的偏好」才會記住。</p>
          </div>
          {candidate && (
            <div className="memory-preview" role="region" aria-label="確認這個習慣">
              <p className="memory-preview-label">Manna 整理成這一句：</p>
              <p className="memory-preview-statement">{candidate.statement}</p>
              {replaced && <p className="field-hint">會取代原本的：{replaced}</p>}
              <div className="memory-preview-actions">
                <button
                  type="button"
                  className="primary-button"
                  disabled={busy}
                  onClick={() => {
                    const superseded = habits.accept();
                    if (superseded.length > 0) setMessage(`已改用這一句，取代先前確認的「${superseded.join("」「")}」。`);
                  }}
                >
                  確認
                </button>
                <button
                  type="button"
                  className="text-link is-plain"
                  disabled={busy}
                  onClick={() => void run(habits.reject)}
                >
                  不要這句
                </button>
              </div>
            </div>
          )}
          {queued.length > 0 && (
            <div className="memory-queued" role="region" aria-label="確認好、等你儲存的習慣">
              <h3>確認好、等你儲存的習慣</h3>
              <ul className="memory-list">
                {queued.map(({ candidate: c, error }) => {
                  const replacing = replacedText(c);
                  const boxBusy = draft.trim() !== "" || candidate !== null;
                  return (
                    <li key={c.id}>
                      <div>
                        <strong>{c.statement}</strong>
                        {replacing && <small>會取代原本的：{replacing}</small>}
                        {error && <small className="memory-queued-error">沒有記住：{error}</small>}
                      </div>
                      {error && (
                        <button
                          type="button"
                          className="text-link is-plain"
                          disabled={busy || boxBusy}
                          title={boxBusy ? "先處理「新增一個習慣」裡的內容" : undefined}
                          onClick={() => {
                            habits.rewrite(c.id);
                            field.current?.focus();
                          }}
                        >
                          重新整理<span className="sr-only">：{c.statement}</span>
                        </button>
                      )}
                      <button
                        type="button"
                        className="text-link is-plain"
                        disabled={busy}
                        onClick={() => habits.unqueue(c.id)}
                      >
                        不要這句<span className="sr-only">：{c.statement}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
              <p className="field-hint">按最下面的「儲存我的偏好」就會記住。請在整理後 15 分鐘內儲存，太久要重新整理一次。</p>
            </div>
          )}

          <p className="memory-count">
            <strong>目前記住 {active.length} 個習慣</strong>（最多 {max} 個，可以隨時修改或停用）
          </p>
          <ul className="prefs-small-print">
            <li>某一次你另外交代的要求，會比習慣優先。</li>
            <li>備課時你說「之後都要…」，Manna 會問你要不要記成習慣。</li>
            <li>為了研究，你每次的修改都會留下紀錄。</li>
          </ul>
          <p className="prefs-privacy">請不要寫學生姓名、健康、家庭等個人資料。</p>

          {(data.pending?.length ?? 0) > 0 && (
            <div className="memory-pending">
              <h3>Manna 問你要不要記住的習慣</h3>
              <MemorySuggestionCards
                items={data.pending ?? []}
                onDone={(id) => habits.setData((d) => d && { ...d, pending: (d.pending ?? []).filter((c) => c.id !== id) })}
                onRemembered={() => void habits.reload()}
              />
            </div>
          )}
          {active.length >= HABIT_SEARCH_FROM && (
            <div className="memory-search">
              <label className="field-label" htmlFor="memory-search">
                搜尋習慣
              </label>
              <input
                id="memory-search"
                type="search"
                value={search}
                placeholder="輸入關鍵字"
                onChange={(e) => setSearch(e.target.value)}
              />
              {needle && (
                <p className="field-hint" role="status">
                  找到 {matching.length} 個。
                </p>
              )}
            </div>
          )}
          {groups.map((g) => (
            <section key={g.name} className="memory-group" aria-label={`${g.name}（${g.items.length} 個）`}>
              <h3>
                {g.name}
                <small>（{g.items.length} 個）</small>
              </h3>
              <ul className="memory-list">
                {g.items.map((m) => (
                  <li key={m.id}>
                    <div>
                      <strong>{m.statement}</strong>
                      <small>記住於 {dateTime(m.valid_at)}</small>
                    </div>
                    <button
                      type="button"
                      className="secondary-button"
                      disabled={busy}
                      onClick={() => {
                        habits.setDraft(`之後${m.statement}`);
                        setMessage(null);
                        field.current?.focus();
                      }}
                    >
                      修改<span className="sr-only">：{m.statement}</span>
                    </button>
                    <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setRemoving(m)}>
                      停用<span className="sr-only">：{m.statement}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          ))}
          {history.length > 0 && (
            <details className="memory-history">
              <summary>以前的版本（{history.length} 個）</summary>
              <ul className="memory-list">
                {history.map((m) => (
                  <li key={m.id}>
                    <div>
                      <strong>{m.statement}</strong>
                      <small>
                        {dateTime(m.valid_at)} 至 {dateTime(m.invalid_at!)}，{m.superseded_by ? "已改成新的習慣" : "已停用"}
                      </small>
                      {m.superseded_by && (
                        <span>改成：{data.memories.find((next) => next.id === m.superseded_by)?.statement}</span>
                      )}
                    </div>
                  </li>
                ))}
              </ul>
            </details>
          )}
        </>
      )}
      {message && <Notice tone="success">{message}</Notice>}
      <ErrorText message={error ?? habits.loadError} />
      {removing && (
        <Dialog title="停用這個習慣" busy={busy} onClose={() => setRemoving(null)}>
          <p>{removing.statement}</p>
          <p>停用後，產生學習單時不再照這個習慣做；已經做好的學習單不受影響。</p>
          <button type="button" className="primary-button" disabled={busy} onClick={() => void remove()}>
            確認停用
          </button>
          <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setRemoving(null)}>
            取消
          </button>
        </Dialog>
      )}
    </section>
  );
}
