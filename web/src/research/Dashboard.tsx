import { useCallback, useEffect, useMemo, useState } from "react";
import { GoogleButton } from "../components/GoogleButton";
import { loadToken } from "../lib/storage";
import {
  research, RequestError, saveBlob, type CoreFormat, type Entry, type Format, type GraphScope, type Overview,
  type Teacher, type Worksheet,
} from "./client";
import { GraphView, type GraphPicture, type TeacherRef, type WorksheetRef } from "./GraphView";

const labelOf: Record<string, string> = {
  prep: "備課對話", lesson: "課例", direct: "獨立學習單", draft_review: "初稿檢核",
  home: "首頁備課對話", create: "建立學習單",
  community_remix: "社群改編", community_compose: "社群合成", unknown: "未記錄",
  operation: "老師操作", version: "學習單版本", model: "AI 呼叫", decision: "採用紀錄",
  request: "老師的要求", block_request: "改這一區", siop: "SIOP 檢核", draft_version: "初稿版本",
  draft_check: "初稿檢核", draft_decision: "初稿處理",
  created: "建立", generate: "產出", regenerate: "重新產出", revise: "修訂", edit: "手動編輯",
  undo: "復原", shown: "顯示", blocked: "擋下", timeout: "逾時", error: "失敗",
  pending: "進行中", done: "完成", failed: "失敗", running: "進行中",
  adopt: "採用", reject: "拒絕", keep: "保留原設計", not_applicable: "不適用",
  worksheet_created: "建立學習單", worksheet_generated: "產出學習單",
  worksheet_edited: "手動編輯學習單", worksheet_exported: "匯出學習單",
  worksheet_bundle_exported: "匯出學習單組合", prep_turn_created: "送出備課對話",
  draft_review_converted: "初稿轉入學習單", draft_review_revision_help: "選擇初稿修改協助",
  worksheet_text_polish_decided: "學習單文字潤飾決定",
  worksheet_block_revise_started: "送出區塊修訂",
  worksheet_block_regenerated: "重新產出區塊",
};

const number = new Intl.NumberFormat("zh-TW");
const datetime = new Intl.DateTimeFormat("zh-TW", {
  dateStyle: "medium", timeStyle: "medium", timeZone: "Asia/Taipei",
});
const label = (value: string) => labelOf[value] ?? value;
const date = (value: string) => datetime.format(new Date(value));
const message = (error: unknown) => error instanceof RequestError ? error.message : "暫時無法連線，請再試一次。";

type Reauthenticate = () => void;
/** The worksheet being looked at: from the list, or a worksheet point on the graph. */
type Sheet = Pick<Worksheet, "id" | "title">;
type View = "list" | "graph";

function useLoad<T>(load: (signal: AbortSignal) => Promise<T>, reauthenticate?: Reauthenticate) {
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<{ load: typeof load; attempt: number; value: T | null; error: unknown }>();
  useEffect(() => {
    const controller = new AbortController();
    void load(controller.signal).then((value) => {
      if (!controller.signal.aborted) setResult({ load, attempt, value, error: null });
    }).catch((error: unknown) => {
      if (controller.signal.aborted) return;
      if (error instanceof RequestError && error.status === 401 && reauthenticate) reauthenticate();
      else setResult({ load, attempt, value: null, error });
    });
    return () => controller.abort();
  }, [load, attempt, reauthenticate]);
  const current = result?.load === load && result.attempt === attempt ? result : null;
  return { value: current?.value ?? null, error: current?.error ?? null, retry: () => setAttempt((n) => n + 1) };
}

function LoadState({ error, retry }: { error: unknown; retry: () => void }) {
  if (!error) return <p role="status" className="research-muted">載入中…</p>;
  return (
    <div className="research-error">
      <p role="alert">{message(error)}</p>
      <button type="button" onClick={retry}>再試一次</button>
    </div>
  );
}

/** Signs in with the same Google sign-in as the site, which comes back to /dashboard with the
 *  site's session (read from storage on load). */
function Login() {
  /** undefined while asking. */
  const [google, setGoogle] = useState<boolean | undefined>(undefined);
  useEffect(() => {
    let current = true;
    void research.authConfig().then((value) => { if (current) setGoogle(value?.google === true); });
    return () => { current = false; };
  }, []);
  return (
    <section className="research-panel research-login" aria-labelledby="research-login-title">
      <h1 id="research-login-title">研究儀表板</h1>
      {google === undefined && <p role="status" className="research-muted">載入中…</p>}
      {google === true && (
        <>
          <p>請用主持人的帳號登入。研究資料只開放給 12 小時內登入的主持人。</p>
          <GoogleButton next="/dashboard" />
        </>
      )}
      {google === false && (
        <p role="alert">目前無法登入：伺服器沒有開啟 Google 登入，或暫時連不上。請稍後再試，或聯絡計畫團隊。</p>
      )}
    </section>
  );
}

function Pager({ offset, next, back, forward }: {
  offset: number; next: number | null; back: () => void; forward: (offset: number) => void;
}) {
  if (!offset && next === null) return null;
  return (
    <nav className="research-controls" aria-label="分頁">
      <button type="button" disabled={!offset} onClick={back}>上一頁</button>
      <span className="research-muted">從第 {offset + 1} 筆開始</span>
      <button type="button" disabled={next === null} onClick={() => { if (next !== null) forward(next); }}>下一頁</button>
    </nav>
  );
}

function OverviewPanel({ value }: { value: Overview }) {
  const ranked = Object.entries(value.entries).sort((a, b) => b[1] - a[1]);
  const model = number.format(value.model_calls);
  const adoption = value.reviewed ? `${Math.round(100 * value.adopted / value.reviewed)}%` : "—";
  return (
    <>
      <dl className="research-metrics">
        <div><dt>老師</dt><dd>{number.format(value.teachers)}</dd></div>
        <div><dt>學習單</dt><dd>{number.format(value.worksheets)}</dd></div>
        <div><dt>已確認的 AI 呼叫</dt><dd>{model}</dd>
          {value.estimated_calls > 0 && <dd className="research-muted">另有 {number.format(value.estimated_calls)} 筆推估</dd>}</div>
        <div><dt>採用或修改後採用</dt><dd>{adoption}</dd>
          <dd className="research-muted">依已記錄的 {number.format(value.reviewed)} 筆處理</dd></div>
      </dl>
      <section className="research-panel" aria-labelledby="research-entry-summary">
        <h2 id="research-entry-summary">學習單入口</h2>
        {ranked.length ? <ul className="research-ranking">
          {ranked.map(([entry, count]) => (
            <li key={entry}>
              <div><span>{label(entry)}</span><span>{number.format(count)} 份</span></div>
              <meter min={0} max={Math.max(1, value.worksheets)} value={count} aria-label={label(entry)} />
            </li>
          ))}
        </ul> : <p className="research-muted">目前沒有學習單紀錄。</p>}
      </section>
    </>
  );
}

function Teachers({ token, chosen, select, reauthenticate }: {
  token: string; chosen?: TeacherRef; select: (teacher: TeacherRef) => void; reauthenticate: Reauthenticate;
}) {
  const [offset, setOffset] = useState(0);
  const load = useCallback((signal: AbortSignal) => research.teachers(token, offset, signal), [token, offset]);
  const result = useLoad(load, reauthenticate);
  return (
    <aside className="research-panel research-teachers" aria-labelledby="research-teacher-list">
      <h2 id="research-teacher-list">老師</h2>
      {result.value ? (
        <>
          <ul className="research-list">
            {result.value.items.map((teacher) => (
              <li key={teacher.id}>
                <button type="button" aria-pressed={chosen?.id === teacher.id} onClick={() => select(teacher)}>
                  <strong>{teacher.research_id}</strong><span>{number.format(teacher.worksheet_count)} 份</span>
                  <span className="research-muted">{experienceLabel(teacher)}</span>
                </button>
              </li>
            ))}
          </ul>
          {!result.value.items.length && <p className="research-muted">目前沒有教師紀錄。</p>}
          <Pager offset={offset} next={result.value.next_offset}
            back={() => setOffset(Math.max(0, offset - 30))} forward={setOffset} />
        </>
      ) : <LoadState error={result.error} retry={result.retry} />}
    </aside>
  );
}

/** #287: years of teaching as the export has it (start year, groupings), or what P1 still holds. */
function experienceLabel(teacher: Teacher): string {
  if (typeof teacher.experience_years === "number") {
    const gap = teacher.teaching_break_years ? `，離開 ${teacher.teaching_break_years} 年` : "";
    return `${teacher.teaching_start_year} 學年度起${gap} · 年資 ${teacher.experience_years} 年`
      + ` · TALIS ${teacher.exp_talis} · VITAE ${teacher.exp_vitae} · ${teacher.exp_10yr}`;
  }
  return teacher.experience_legacy ? `年資未補填（舊答案 ${teacher.experience_legacy} 年）` : "年資未填";
}

function Worksheets({ token, teacher, select, reauthenticate }: {
  token: string; teacher: TeacherRef; select: (worksheet: Worksheet) => void; reauthenticate: Reauthenticate;
}) {
  const [offset, setOffset] = useState(0);
  const load = useCallback((signal: AbortSignal) => research.worksheets(token, teacher.id, offset, signal),
    [token, teacher.id, offset]);
  const result = useLoad(load, reauthenticate);
  if (!result.value) return <LoadState error={result.error} retry={result.retry} />;
  return (
    <>
      <ul className="research-list">
        {result.value.items.map((worksheet) => (
          <li key={worksheet.id}>
            <button type="button" onClick={() => select(worksheet)}>
              <strong>{worksheet.title || "未命名學習單"}</strong>
              <span className="research-muted">
                {worksheet.prep_entry === "home" ? "首頁備課對話" : worksheet.prep_entry === "create" ? "建立學習單" : label(worksheet.entry)}
                {" · "}{date(worksheet.created_at)}{" · "}{worksheet.version_count} 版 · {worksheet.model_count} 次 AI
                {worksheet.estimated_model_count > 0 && ` · 推估 ${worksheet.estimated_model_count} 次 AI`}
                {worksheet.has_template && " · 有範本"}{worksheet.deleted_at && " · 已隱藏"}
              </span>
            </button>
          </li>
        ))}
      </ul>
      {!result.value.items.length && <p className="research-muted">這位老師目前沒有學習單紀錄。</p>}
      <Pager offset={offset} next={result.value.next_offset}
        back={() => setOffset(Math.max(0, offset - 30))} forward={setOffset} />
    </>
  );
}

function Details({ data }: { data: Record<string, unknown> }) {
  const prompt = data.prompt && typeof data.prompt === "object" ? data.prompt as Record<string, unknown> : null;
  const hasModel = typeof data.model === "string";
  return (
    <div className="research-detail">
      {hasModel && (
        <p><strong>{String(data.model)}</strong> · {label(String(data.status ?? "unknown"))}
          {typeof data.latency_ms === "number" && ` · ${number.format(data.latency_ms)} ms`}
          {typeof data.attempt === "number" && ` · 第 ${data.attempt} 次呼叫`}</p>
      )}
      {typeof data.prompt_purged_at === "string" &&
        <p className="research-muted">來源教材已刪除，原始提示詞副本已清除。</p>}
      {prompt && (
        <section>
          <h3>呼叫時保存的提示詞</h3>
          {typeof prompt.system === "string" && <><h4>系統提示詞</h4><pre>{prompt.system}</pre></>}
          {typeof prompt.user === "string" && <><h4>使用者提示詞</h4><pre>{prompt.user}</pre></>}
          {Array.isArray(prompt.messages) && <pre>{JSON.stringify(prompt.messages, null, 2)}</pre>}
        </section>
      )}
      {hasModel && data.output !== null && data.output !== undefined &&
        <section><h3>模型回應</h3><pre>{JSON.stringify(data.output, null, 2)}</pre></section>}
      <details open={!hasModel}>
        <summary>完整留存紀錄</summary>
        <pre>{JSON.stringify(data, null, 2)}</pre>
      </details>
    </div>
  );
}

function EventDetail({ token, worksheet, entry, reauthenticate }: {
  token: string; worksheet: number; entry: Entry; reauthenticate: Reauthenticate;
}) {
  const load = useCallback((signal: AbortSignal) => research.detail(token, worksheet, entry, signal),
    [token, worksheet, entry]);
  const result = useLoad(load, reauthenticate);
  return result.value ? <Details data={result.value.details} />
    : <LoadState error={result.error} retry={result.retry} />;
}

function CoreDetail({ token, teacher, id, reauthenticate }: {
  token: string; teacher: number; id: number; reauthenticate: Reauthenticate;
}) {
  const load = useCallback((signal: AbortSignal) => research.coreDetail(token, teacher, id, signal),
    [token, teacher, id]);
  const result = useLoad(load, reauthenticate);
  return result.value ? <Details data={result.value} /> : <LoadState error={result.error} retry={result.retry} />;
}

function Core({ token, teacher, reauthenticate }: { token: string; teacher: number; reauthenticate: Reauthenticate }) {
  const [offset, setOffset] = useState(0);
  const [opened, setOpened] = useState<number | null>(null);
  const load = useCallback((signal: AbortSignal) => research.core(token, teacher, offset, signal),
    [token, teacher, offset]);
  const result = useLoad(load, reauthenticate);
  if (!result.value) return <LoadState error={result.error} retry={result.retry} />;
  return (
    <>
      <ul className="research-list">
        {result.value.items.map((entry) => (
          <li key={entry.id}>
            <button type="button" aria-expanded={opened === entry.id}
              onClick={() => setOpened((id) => id === entry.id ? null : entry.id)}>
              <strong>{entry.unit_title || "未命名單元"} · {entry.question_id} · 第 {entry.level} 層</strong>
              <span className="research-muted">{date(entry.created_at)}
                {entry.continued === true && " · 繼續"}{entry.continued === false && " · 未繼續"}</span>
            </button>
            {opened === entry.id &&
              <CoreDetail token={token} teacher={teacher} id={entry.id} reauthenticate={reauthenticate} />}
          </li>
        ))}
      </ul>
      {!result.value.items.length && <p className="research-muted">這位老師目前沒有 CoRe 協助紀錄。</p>}
      <Pager offset={offset} next={result.value.next_offset}
        back={() => setOffset(Math.max(0, offset - 30))} forward={setOffset} />
    </>
  );
}

type DownloadTarget = { kind: "worksheet"; worksheet: number } | { kind: "core"; teacher: number };

function Download({ token, target, reauthenticate }: {
  token: string; target: DownloadTarget; reauthenticate: Reauthenticate;
}) {
  const core = target.kind === "core";
  const [format, setFormat] = useState<Format>("csv");
  const [limit, setLimit] = useState(200);
  const [offset, setOffset] = useState(0);
  const [next, setNext] = useState<number | null>(null);
  const [checksum, setChecksum] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function download(start: number) {
    setBusy(true);
    setError("");
    try {
      const file = target.kind === "core"
        ? await research.coreDownload(token, target.teacher, format as CoreFormat, start, limit)
        : await research.download(token, target.worksheet, format, start, limit);
      setOffset(start);
      setNext(file.next);
      setChecksum(file.checksum);
    } catch (err) {
      if (err instanceof RequestError && err.status === 401) reauthenticate();
      else setError(message(err));
    } finally {
      setBusy(false);
    }
  }
  return (
    <details className="research-download">
      <summary>{core ? "下載 CoRe 紀錄" : "下載歷程"}</summary>
      <p className="research-muted">{core
        ? "每一題的答案版本與時間、開過的協助層級、看過的範例，以及「Manna 有個問題想問你」是否點開、回答了什麼。CSV 和 JSONL 內容相同。"
        : "CSV 和 XLSX 提供時間軸摘要。JSONL 包含每筆留存的內容。"}</p>
      <div className="research-controls">
        <label>格式 <select value={format} disabled={busy} onChange={(event) => {
          setFormat(event.target.value as Format);
          setOffset(0);
          setNext(null);
          setChecksum(null);
        }}>
          <option value="csv">CSV</option>{!core && <option value="xlsx">XLSX</option>}
          <option value="jsonl">JSONL</option>
        </select></label>
        <label>每批 <select value={limit} disabled={busy} onChange={(event) => setLimit(Number(event.target.value))}>
          {[25, 50, 100, 200, 500].map((n) => <option key={n} value={n}>{n} 筆</option>)}
        </select></label>
        <button type="button" disabled={busy} onClick={() => void download(0)}>{busy ? "下載中…" : "從頭下載"}</button>
        {next !== null && <button type="button" disabled={busy} onClick={() => void download(next)}>下載下一批</button>}
      </div>
      {checksum && <p className="research-checksum" role="status">第 {offset + 1} 筆起 · SHA-256 <code>{checksum}</code></p>}
      {error && <p className="research-error" role="alert">{error}</p>}
    </details>
  );
}

function Timeline({ token, worksheet, reauthenticate }: {
  token: string; worksheet: Sheet; reauthenticate: Reauthenticate;
}) {
  const [offset, setOffset] = useState(0);
  const [opened, setOpened] = useState("");
  const load = useCallback((signal: AbortSignal) => research.timeline(token, worksheet.id, offset, signal),
    [token, worksheet.id, offset]);
  const result = useLoad(load, reauthenticate);
  return (
    <>
      <Download token={token} target={{ kind: "worksheet", worksheet: worksheet.id }}
        reauthenticate={reauthenticate} />
      {result.value ? (
        <>
          <ol className="research-list research-timeline">
            {result.value.items.map((entry) => {
              const key = `${entry.kind}:${entry.event_id}`;
              return (
                <li key={key}>
                  <button type="button" aria-expanded={opened === key}
                    onClick={() => setOpened((previous) => previous === key ? "" : key)}>
                    <span><strong>{label(entry.kind)}</strong>{" · "}{label(entry.label)}
                      {entry.estimated && <span className="research-estimate">推估</span>}</span>
                    <time className="research-muted" dateTime={entry.created_at}>{date(entry.created_at)}</time>
                  </button>
                  {opened === key &&
                    <EventDetail token={token} worksheet={worksheet.id} entry={entry} reauthenticate={reauthenticate} />}
                </li>
              );
            })}
          </ol>
          {!result.value.items.length && <p className="research-muted">目前沒有製作歷程。</p>}
          <Pager offset={offset} next={result.value.next_offset}
            back={() => { setOpened(""); setOffset(Math.max(0, offset - 50)); }}
            forward={(next) => { setOpened(""); setOffset(next); }} />
        </>
      ) : <LoadState error={result.error} retry={result.retry} />}
    </>
  );
}

/** #366: every teacher's work and how it connects, one teacher's, or one worksheet's line. */
function ScopedGraph({ token, scope, openTeacher, openWorksheet, reauthenticate }: {
  token: string; scope: GraphScope; reauthenticate: Reauthenticate;
  openTeacher: (teacher: TeacherRef) => void;
  openWorksheet: (worksheet: WorksheetRef, view: View) => void;
}) {
  const load = useCallback((signal: AbortSignal) => research.graph(token, scope, signal), [token, scope]);
  const result = useLoad(load, reauthenticate);
  const focus = scope.kind === "all" ? null : `${scope.kind}:${scope.id}`;
  // The log row is written first; without it the file is not saved.
  const download = useCallback(async (picture: GraphPicture) => {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", picture.bytes));
    const sha256 = Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("");
    try {
      await research.graphExport(token, scope, {
        format: picture.format, sha256, nodes: picture.nodes, edges: picture.edges, filters: picture.filters,
      });
    } catch (error) {
      if (error instanceof RequestError && error.status === 401) {
        reauthenticate();
        return;
      }
      throw new Error(message(error));
    }
    const name = `graph-${scope.kind === "all" ? "all" : `${scope.kind}-${scope.id}`}.${picture.format}`;
    saveBlob(new Blob([picture.bytes], { type: picture.format === "svg" ? "image/svg+xml" : "image/png" }), name);
  }, [token, scope, reauthenticate]);
  return result.value
    ? <GraphView graph={result.value} focus={focus} onOpenTeacher={openTeacher} onOpenWorksheet={openWorksheet}
      onDownload={download} />
    : <LoadState error={result.error} retry={result.retry} />;
}

function ViewSwitch({ view, set }: { view: View; set: (view: View) => void }) {
  return (
    <div className="research-controls" role="group" aria-label="呈現方式">
      <button type="button" aria-pressed={view === "list"} onClick={() => set("list")}>清單</button>
      <button type="button" aria-pressed={view === "graph"} onClick={() => set("graph")}>圖譜</button>
    </div>
  );
}

function Report({ token, reauthenticate }: { token: string; reauthenticate: Reauthenticate }) {
  const [teacher, setTeacher] = useState<TeacherRef>();
  const [worksheet, setWorksheet] = useState<Sheet>();
  const [section, setSection] = useState<"worksheets" | "core">("worksheets");
  // One choice for every level: a PI drilling down the graph stays on the graph.
  const [view, setView] = useState<View>("list");
  const overview = useCallback((signal: AbortSignal) => research.overview(token, signal), [token]);
  const summary = useLoad(overview, reauthenticate);
  const scope = useMemo<GraphScope>(() => worksheet ? { kind: "worksheet", id: worksheet.id }
    : teacher ? { kind: "teacher", id: teacher.id } : { kind: "all" }, [teacher, worksheet]);
  const select = useCallback((next?: TeacherRef) => {
    setTeacher(next);
    setWorksheet(undefined);
    setSection("worksheets");
  }, []);
  const openWorksheet = useCallback((next: WorksheetRef, nextView: View) => {
    if (next.teacher) setTeacher(next.teacher);
    setWorksheet({ id: next.id, title: next.title });
    setSection("worksheets");
    setView(nextView);
  }, []);
  return (
    <div className="research-layout">
      <Teachers token={token} chosen={teacher} select={select} reauthenticate={reauthenticate} />
      <main id="research-main">
        {teacher && <nav className="research-controls" aria-label="所在位置">
          <button type="button" onClick={() => select()}>總覽</button>
          {worksheet && <button type="button" onClick={() => setWorksheet(undefined)}>{teacher.research_id} 的學習單</button>}
        </nav>}
        <div className="research-head">
          <h1>{!teacher ? "研究儀表板" : worksheet ? worksheet.title || "未命名學習單" : teacher.research_id}</h1>
          <ViewSwitch view={view} set={setView} />
        </div>
        {view === "graph" ? (
          <ScopedGraph key={scope.kind === "all" ? "all" : `${scope.kind}:${scope.id}`} token={token} scope={scope}
            openTeacher={select} openWorksheet={openWorksheet} reauthenticate={reauthenticate} />
        ) : !teacher ? (
          summary.value ? <OverviewPanel value={summary.value} /> : <LoadState error={summary.error} retry={summary.retry} />
        ) : (
          <section className="research-panel">
            {worksheet ? (
              <>
                <h2>製作歷程</h2>
                <Timeline key={worksheet.id} token={token} worksheet={worksheet} reauthenticate={reauthenticate} />
              </>
            ) : (
              <>
                <div className="research-controls" role="group" aria-label="紀錄種類">
                  <button type="button" aria-pressed={section === "worksheets"} onClick={() => setSection("worksheets")}>學習單</button>
                  <button type="button" aria-pressed={section === "core"} onClick={() => setSection("core")}>單元 CoRe 協助</button>
                </div>
                {section === "core" ? (
                  <>
                    <Download key={`core-${teacher.id}`} token={token}
                      target={{ kind: "core", teacher: teacher.id }} reauthenticate={reauthenticate} />
                    <Core key={teacher.id} token={token} teacher={teacher.id} reauthenticate={reauthenticate} />
                  </>
                ) : <Worksheets key={teacher.id} token={token} teacher={teacher} select={setWorksheet} reauthenticate={reauthenticate} />}
              </>
            )}
          </section>
        )}
      </main>
    </div>
  );
}

export function Dashboard() {
  const [token, setToken] = useState(loadToken);
  const session = useCallback((signal: AbortSignal) => token ? research.session(token, signal)
    : Promise.reject(new RequestError(401, "請先登入。")), [token]);
  const access = useLoad(session);
  const reauthenticate = useCallback(() => setToken(null), []);
  const expiresAt = access.value?.expires_at;
  useEffect(() => {
    if (!expiresAt || !token) return;
    const controller = new AbortController();
    const schedule = Math.max(0, Date.parse(expiresAt) - Date.now());
    const timer = window.setTimeout(reauthenticate, schedule);
    const check = (event: PageTransitionEvent) => {
      if (!event.persisted) return;
      void research.session(token, controller.signal).catch(() => {
        if (!controller.signal.aborted) reauthenticate();
      });
    };
    window.addEventListener("pageshow", check);
    return () => {
      controller.abort();
      window.clearTimeout(timer);
      window.removeEventListener("pageshow", check);
    };
  }, [expiresAt, token, reauthenticate]);
  const status = access.error instanceof RequestError ? access.error.status : null;
  return (
    <div className="research-shell">
      <header className="research-header">
        <a href="/" className="research-brand">Manna DLS</a>
        <span>研究資料</span>
        <a href="/" className="research-return">回到備課首頁</a>
      </header>
      {access.value && token ? <Report token={token} reauthenticate={reauthenticate} />
        : !token || status === 401 ? <Login />
        : status === 403 ? (
          <section className="research-panel research-login">
            <h1>研究儀表板</h1><p role="alert">此頁僅限主持人查閱。</p>
            <button type="button" onClick={reauthenticate}>使用主持人帳號登入</button>
          </section>
        ) : <main className="research-panel research-login">
          <h1>研究儀表板</h1><LoadState error={access.error} retry={access.retry} />
        </main>}
    </div>
  );
}
