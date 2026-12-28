import { useCallback, useEffect, useMemo, useState } from "react";
import { GoogleButton } from "../components/GoogleButton";
import { saveBlob } from "../lib/download";
import { SCHOOL_TRACK_LABELS } from "../lib/labels";
import { loadToken } from "../lib/storage";
import {
  collect, research, RequestError, type CoreFormat, type Entry, type Format, type GraphScope,
  type Overview, type Teacher, type Worksheet, type WorksheetRecord,
} from "./client";
import {
  DEFAULT_SORT, consentText, dateTimeOf, downloadRefusal, duration, experienceFull, experienceShort, kindCounts,
  nextSort, placeSearch, readPlace, teacherMatches, timeOf, timelineDays, timelineSpan, worksheetRows,
  type Place, type Section, type Sort, type SortKey, type View,
} from "./dashboardModel";
import { Explanations } from "./Explanations";
import { GraphView, type GraphPicture, type TeacherRef, type WorksheetRef } from "./GraphView";
import { ModelComparison } from "./ModelComparison";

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
const label = (value: string) => labelOf[value] ?? value;
const message = (error: unknown) => error instanceof RequestError ? error.message : "暫時無法連線，請再試一次。";
export const trackLabel = (value: string) => (SCHOOL_TRACK_LABELS as Record<string, string>)[value] ?? value;
const untitled = (title: string) => title || "未命名學習單";
/** Where a worksheet was started: the 備課對話 says from which page. */
const entryLabel = (sheet: Worksheet) =>
  sheet.prep_entry === "home" ? "首頁備課對話" : sheet.prep_entry === "create" ? "建立學習單" : label(sheet.entry);
/** A step that comes this long or more after the one before it is marked as a pause. */
const PAUSE_MS = 60 * 60 * 1000;

type Reauthenticate = () => void;
/** The worksheet being looked at: from the list, or a worksheet point on the graph. */
type Sheet = Pick<Worksheet, "id" | "title">;

export function useLoad<T>(load: (signal: AbortSignal) => Promise<T>, reauthenticate?: Reauthenticate) {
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

export function LoadState({ error, retry }: { error: unknown; retry: () => void }) {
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
          <GoogleButton next={`/dashboard${window.location.search}`} />
        </>
      )}
      {google === false && (
        <p role="alert">目前無法登入：伺服器沒有開啟 Google 登入，或暫時連不上。請稍後再試，或聯絡計畫團隊。</p>
      )}
    </section>
  );
}

export function Pager({ offset, next, back, forward }: {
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

function Teachers({ token, chosen, select, hidden, reauthenticate }: {
  token: string; chosen: number | null; select: (teacher: TeacherRef) => void; hidden: boolean;
  reauthenticate: Reauthenticate;
}) {
  const [query, setQuery] = useState("");
  const load = useCallback((signal: AbortSignal) => collect((offset) => research.teachers(token, offset, signal)),
    [token]);
  const result = useLoad(load, reauthenticate);
  const all = result.value?.items;
  const shown = useMemo(() => all?.filter((teacher) => teacherMatches(teacher, query)) ?? [], [all, query]);
  return (
    <aside id="research-teachers" className="research-panel research-teachers" aria-labelledby="research-teacher-list"
      hidden={hidden}>
      <h2 id="research-teacher-list">老師</h2>
      {result.value && all ? (
        <>
          {all.length > 0 && (
            <label className="research-search">搜尋研究代號
              <input type="search" value={query} onChange={(event) => setQuery(event.target.value)} />
            </label>
          )}
          <p className="research-muted research-count">
            {query.trim() ? `找到 ${number.format(shown.length)} 位` : `共 ${number.format(all.length)} 位`}
          </p>
          <ul className="research-list">
            {shown.map((teacher) => (
              <li key={teacher.id}>
                <button type="button" aria-pressed={chosen === teacher.id} onClick={() => select(teacher)}>
                  <strong>{teacher.research_id}</strong><span>{number.format(teacher.worksheet_count)} 份</span>
                  <span className="research-muted">{experienceShort(teacher)}
                    {teacher.exportable === false && <>{" "}<span className="research-tag">不能匯出</span></>}</span>
                </button>
              </li>
            ))}
          </ul>
          {!all.length ? <p className="research-muted">目前沒有教師紀錄。</p>
            : !shown.length && <p className="research-muted">沒有符合的研究代號。</p>}
          {result.value.more && <p className="research-muted">只列出前 {number.format(all.length)} 位。</p>}
        </>
      ) : <LoadState error={result.error} retry={result.retry} />}
    </aside>
  );
}

/** #287 and the teacher page's header: everything the list leaves out. */
function TeacherFacts({ teacher }: { teacher: Teacher }) {
  const consent = consentText(teacher);
  return (
    <dl className="research-facts" aria-label="老師資料">
      <div><dt>學習單</dt><dd>{number.format(teacher.worksheet_count)} 份</dd></div>
      <div><dt>學校類型</dt><dd>{trackLabel(teacher.school_track)}</dd></div>
      <div><dt>教學經歷</dt><dd>{experienceFull(teacher)}</dd></div>
      {consent && <div><dt>研究同意</dt><dd>{consent}</dd></div>}
    </dl>
  );
}

const COLUMNS: { key: SortKey; text: string; numeric?: boolean }[] = [
  { key: "title", text: "標題" }, { key: "created", text: "建立時間" },
  { key: "versions", text: "版本", numeric: true }, { key: "models", text: "AI 呼叫", numeric: true },
];

function Worksheets({ token, teacher, open, reauthenticate }: {
  token: string; teacher: number; open: (worksheet: Worksheet) => void; reauthenticate: Reauthenticate;
}) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort>(DEFAULT_SORT);
  const load = useCallback(
    (signal: AbortSignal) => collect((offset) => research.worksheets(token, teacher, offset, signal)),
    [token, teacher]);
  const result = useLoad(load, reauthenticate);
  const all = result.value?.items;
  const rows = useMemo(() => all ? worksheetRows(all, query, sort) : [], [all, query, sort]);
  if (!result.value || !all) return <LoadState error={result.error} retry={result.retry} />;
  if (!all.length) return <p className="research-muted">這位老師目前沒有學習單紀錄。</p>;
  const heading = ({ key, text, numeric }: (typeof COLUMNS)[number]) => (
    <th key={key} scope="col" className={numeric ? "is-number" : undefined}
      aria-sort={sort.key !== key ? "none" : sort.descending ? "descending" : "ascending"}>
      <button type="button" className="research-sort" onClick={() => setSort(nextSort(sort, key))}>
        {text}<span aria-hidden="true">{sort.key !== key ? "" : sort.descending ? " ↓" : " ↑"}</span>
      </button>
    </th>
  );
  const [title, created, versions, models] = COLUMNS;
  return (
    <>
      <div className="research-controls research-filter">
        <label className="research-search">搜尋標題
          <input type="search" value={query} onChange={(event) => setQuery(event.target.value)} />
        </label>
        <span className="research-muted research-count">
          {query.trim() ? `符合 ${number.format(rows.length)} 份，共 ${number.format(all.length)} 份`
            : `共 ${number.format(all.length)} 份`}
        </span>
      </div>
      <div className="research-table-wrap">
        <table className="research-table">
          <caption className="research-sr">學習單；點標題看製作歷程，點欄名排序</caption>
          <thead>
            <tr>
              {title && heading(title)}<th scope="col">入口</th>{created && heading(created)}
              {versions && heading(versions)}{models && heading(models)}<th scope="col">註記</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((sheet) => (
              <tr key={sheet.id} className={sheet.deleted_at ? "is-hidden" : undefined}>
                <th scope="row">
                  <button type="button" className="research-link" onClick={() => open(sheet)}>{untitled(sheet.title)}</button>
                </th>
                <td>{entryLabel(sheet)}</td>
                <td><time dateTime={sheet.created_at}>{dateTimeOf(sheet.created_at)}</time></td>
                <td className="is-number">{number.format(sheet.version_count)}</td>
                <td className="is-number">
                  {sheet.estimated_model_count > 0 &&
                    <span className="research-estimate">另推估 {number.format(sheet.estimated_model_count)}</span>}
                  {number.format(sheet.model_count)}
                </td>
                <td>
                  {sheet.has_template && <span className="research-tag">有範本</span>}
                  {sheet.deleted_at && <span className="research-tag">已隱藏</span>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!rows.length && <p className="research-muted">沒有符合的標題。</p>}
      {result.value.more && <p className="research-muted">只列出最新的 {number.format(all.length)} 份。</p>}
    </>
  );
}

/** Selecting the text and copying it: for browsers or embedded pages that refuse the clipboard API. */
function copyBySelection(text: string): boolean {
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.append(area);
  area.select();
  try {
    // Deprecated, but still the one way to copy when the clipboard API is refused.
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
  }
}

/** Copies a block's text; says whether it worked. */
function CopyButton({ text, what }: { text: string; what: string }) {
  const [state, setState] = useState<"idle" | "done" | "failed">("idle");
  useEffect(() => {
    if (state === "idle") return;
    const timer = window.setTimeout(() => setState("idle"), 2000);
    return () => window.clearTimeout(timer);
  }, [state]);
  const copy = () => {
    const fallback = () => setState(copyBySelection(text) ? "done" : "failed");
    const clipboard = navigator.clipboard as Clipboard | undefined;
    if (!clipboard) fallback();
    else void clipboard.writeText(text).then(() => setState("done"), fallback);
  };
  const shown = state === "done" ? "已複製" : state === "failed" ? "無法複製" : "複製";
  return (
    <>
      <button type="button" className="research-copy" aria-label={`${shown}${what}`} onClick={copy}>{shown}</button>
      <span className="research-sr" role="status">
        {state === "done" ? `已複製${what}` : state === "failed" ? `無法複製${what}，請自行選取` : ""}
      </span>
    </>
  );
}

/** A heading, its copy button and the text, as a block of a record. */
function Block({ title, text, level = 4 }: { title: string; text: string; level?: 3 | 4 }) {
  const Heading = level === 3 ? "h3" : "h4";
  return (
    <div className="research-block">
      <div className="research-block-head"><Heading>{title}</Heading><CopyButton text={text} what={title} /></div>
      <pre>{text}</pre>
    </div>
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
          {typeof prompt.system === "string" && <Block title="系統提示詞" text={prompt.system} />}
          {typeof prompt.user === "string" && <Block title="使用者提示詞" text={prompt.user} />}
          {Array.isArray(prompt.messages) &&
            <Block title="對話訊息" text={JSON.stringify(prompt.messages, null, 2)} />}
        </section>
      )}
      {hasModel && data.output !== null && data.output !== undefined &&
        <section><Block level={3} title="模型回應" text={JSON.stringify(data.output, null, 2)} /></section>}
      <details open={!hasModel}>
        <summary>完整留存紀錄</summary>
        <div className="research-block-head is-end">
          <CopyButton text={JSON.stringify(data, null, 2)} what="完整留存紀錄" />
        </div>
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
              <span className="research-muted">{dateTimeOf(entry.created_at)}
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

type DownloadTarget = { kind: "worksheet"; worksheet: number } | { kind: "core"; teacher: number }
  | { kind: "explanations" };
const DOWNLOADS: Record<DownloadTarget["kind"], { title: string; note: string }> = {
  worksheet: { title: "下載歷程", note: "CSV 和 XLSX 提供時間軸摘要。JSONL 包含每筆留存的內容。" },
  core: {
    title: "下載 CoRe 紀錄",
    note: "每一題的答案版本與時間、開過的協助層級、看過的範例，以及「Manna 有個問題想問你」是否點開、回答了什麼。CSV 和 JSONL 內容相同。",
  },
  explanations: {
    title: "下載採用與說明",
    note: "只含同意研究使用的接手教師，每一大題一列。來源作者沒有同意時，留下這一列，但不含作者的代號、來源和說明文字。修改前後的完整內容只在 JSONL。",
  },
};

/** `refusal` (#710) stands in for the controls when the teacher's records may not be exported. */
export function Download({ token, target, refusal, reauthenticate }: {
  token: string; target: DownloadTarget; refusal: string | null; reauthenticate: Reauthenticate;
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
        : target.kind === "explanations" ? await research.explanationsDownload(token, format, start, limit)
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
  if (refusal) return <p className="research-download research-muted">{refusal}</p>;
  return (
    <details className="research-download">
      <summary>{DOWNLOADS[target.kind].title}</summary>
      <p className="research-muted">{DOWNLOADS[target.kind].note}</p>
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

/** A worksheet's summary: where it started, when, and how much happened. */
function WorksheetFacts({ sheet, entries }: { sheet: WorksheetRecord | null; entries: Entry[] | null }) {
  if (!sheet && !entries) return null;
  const notes = sheet ? [sheet.has_template && "有範本", sheet.deleted_at && "已隱藏"].filter(Boolean) : [];
  return (
    <dl className="research-facts" aria-label="學習單摘要">
      {sheet && (
        <>
          <div><dt>入口</dt><dd>{entryLabel(sheet)}</dd></div>
          <div><dt>建立時間</dt><dd><time dateTime={sheet.created_at}>{dateTimeOf(sheet.created_at)}</time></dd></div>
          <div><dt>版本</dt><dd>{number.format(sheet.version_count)} 版</dd></div>
          <div><dt>AI 呼叫</dt><dd>{number.format(sheet.model_count)} 次
            {sheet.estimated_model_count > 0 && `，另推估 ${number.format(sheet.estimated_model_count)} 次`}</dd></div>
        </>
      )}
      {entries && (
        <div><dt>歷程</dt><dd>{number.format(entries.length)} 筆
          {entries.length > 1 && `，歷時 ${duration(timelineSpan(entries))}`}</dd></div>
      )}
      {notes.length > 0 && <div><dt>註記</dt><dd>{notes.join("、")}</dd></div>}
    </dl>
  );
}

function Timeline({ token, worksheet, record, refusal, reauthenticate }: {
  token: string; worksheet: number; record: WorksheetRecord | null; refusal: string | null;
  reauthenticate: Reauthenticate;
}) {
  const [opened, setOpened] = useState("");
  const [kind, setKind] = useState<string | null>(null);
  const load = useCallback(
    (signal: AbortSignal) => collect((offset) => research.timeline(token, worksheet, offset, signal)),
    [token, worksheet]);
  const result = useLoad(load, reauthenticate);
  const entries = result.value?.items ?? null;
  const counts = useMemo(() => entries ? kindCounts(entries) : [], [entries]);
  const days = useMemo(
    () => timelineDays(entries ? kind === null ? entries : entries.filter((entry) => entry.kind === kind) : []),
    [entries, kind]);
  const show = (next: string | null) => {
    setKind(next);
    setOpened("");
  };
  return (
    <>
      <WorksheetFacts sheet={record} entries={entries} />
      {record && <Download token={token} target={{ kind: "worksheet", worksheet }} refusal={refusal}
        reauthenticate={reauthenticate} />}
      {result.value && entries ? (
        <>
          {counts.length > 1 && (
            <div className="research-controls" role="group" aria-label="顯示種類">
              <button type="button" aria-pressed={kind === null} onClick={() => show(null)}>
                全部 {number.format(entries.length)}
              </button>
              {counts.map(([value, count]) => (
                <button key={value} type="button" aria-pressed={kind === value} onClick={() => show(value)}>
                  {label(value)} {number.format(count)}
                </button>
              ))}
            </div>
          )}
          <ol className="research-days">
            {days.map((day) => (
              <li key={day.day}>
                <h3 className="research-day">
                  <time dateTime={day.day}>{day.label}</time>
                  <span className="research-muted">{number.format(day.rows.length)} 筆</span>
                </h3>
                <ol className="research-list research-timeline">
                  {day.rows.map(({ entry, gap }) => {
                    const key = `${entry.kind}:${entry.event_id}`;
                    return (
                      <li key={key}>
                        <button type="button" aria-expanded={opened === key}
                          onClick={() => setOpened((previous) => previous === key ? "" : key)}>
                          <time className="research-time" dateTime={entry.created_at}>{timeOf(entry.created_at)}</time>
                          <span><strong>{label(entry.kind)}</strong>{" · "}{label(entry.label)}
                            {entry.estimated && <span className="research-estimate">推估</span>}</span>
                          {gap !== null && (
                            <span className={gap >= PAUSE_MS ? "research-gap is-pause" : "research-gap"}>
                              <span className="research-sr">距上一步</span>+{duration(gap)}
                            </span>
                          )}
                        </button>
                        {opened === key &&
                          <EventDetail token={token} worksheet={worksheet} entry={entry} reauthenticate={reauthenticate} />}
                      </li>
                    );
                  })}
                </ol>
              </li>
            ))}
          </ol>
          {!entries.length && <p className="research-muted">目前沒有製作歷程。</p>}
          {result.value.more &&
            <p className="research-muted">只顯示前 {number.format(entries.length)} 筆；完整的歷程請用上面的下載。</p>}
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
      <button type="button" aria-pressed={view === "models"} onClick={() => set("models")}>模型比較</button>
      <button type="button" aria-pressed={view === "explanations"} onClick={() => set("explanations")}>採用與說明</button>
    </div>
  );
}

/** The dashboard's address for a place: the path stays, the query says where. */
const urlOf = (place: Place) => `${window.location.pathname}${placeSearch(place)}`;

function Report({ token, reauthenticate }: { token: string; reauthenticate: Reauthenticate }) {
  // Where the PI is lives in the address, so back, reload, bookmarks and shared links all work;
  // going to a teacher or a worksheet adds a history step, switching a view or a tab does not.
  const [place, setPlace] = useState<Place>(() => readPlace(window.location.search));
  // What was clicked, to title the page before its record arrives.
  const [hint, setHint] = useState<{ teacher?: TeacherRef; sheet?: Sheet }>({});
  const [teachersShown, setTeachersShown] = useState(false);
  useEffect(() => {
    const now = readPlace(window.location.search);
    if (urlOf(now) !== `${window.location.pathname}${window.location.search}`) {
      window.history.replaceState(window.history.state, "", urlOf(now));
    }
    const back = () => setPlace(readPlace(window.location.search));
    window.addEventListener("popstate", back);
    return () => window.removeEventListener("popstate", back);
  }, []);
  const go = useCallback((next: Place, replace = false) => {
    if (urlOf(next) !== `${window.location.pathname}${window.location.search}`) {
      if (replace) window.history.replaceState(window.history.state, "", urlOf(next));
      else window.history.pushState(null, "", urlOf(next));
    }
    if (next.teacher !== place.teacher || next.worksheet !== place.worksheet) window.scrollTo(0, 0);
    setPlace(next);
  }, [place]);

  const overview = useCallback((signal: AbortSignal) => research.overview(token, signal), [token]);
  const summary = useLoad(overview, reauthenticate);
  const teacherLoad = useCallback((signal: AbortSignal) => place.teacher === null ? Promise.resolve(null)
    : research.teacher(token, place.teacher, signal), [token, place.teacher]);
  const teacherRecord = useLoad(teacherLoad, reauthenticate);
  const sheetLoad = useCallback((signal: AbortSignal) => place.worksheet === null ? Promise.resolve(null)
    : research.worksheet(token, place.worksheet, signal), [token, place.worksheet]);
  const sheetRecord = useLoad(sheetLoad, reauthenticate);
  const sheet = sheetRecord.value;
  const teacherId = sheet?.teacher_id ?? place.teacher;
  const teacherName = teacherId === null ? ""
    : teacherRecord.value?.id === teacherId ? teacherRecord.value.research_id
    : sheet?.teacher_id === teacherId && sheet.teacher_research_id ? sheet.teacher_research_id
    : hint.teacher?.id === teacherId ? hint.teacher.research_id
    : teacherRecord.error ? `老師 #${teacherId}` : "…";
  const sheetTitle = place.worksheet === null ? ""
    : sheet ? untitled(sheet.title)
    : hint.sheet?.id === place.worksheet ? untitled(hint.sheet.title)
    : sheetRecord.error ? `學習單 #${place.worksheet}` : "…";

  const scope = useMemo<GraphScope>(() => place.worksheet !== null ? { kind: "worksheet", id: place.worksheet }
    : place.teacher !== null ? { kind: "teacher", id: place.teacher } : { kind: "all" }, [place.teacher, place.worksheet]);
  const openTeacher = useCallback((next?: TeacherRef) => {
    setHint({ teacher: next });
    go({ teacher: next?.id ?? null, worksheet: null, view: place.view, section: "worksheets" });
  }, [go, place.view]);
  const openWorksheet = useCallback((next: WorksheetRef, nextView: View) => {
    setHint((previous) => ({ teacher: next.teacher ?? previous.teacher, sheet: { id: next.id, title: next.title } }));
    go({ teacher: next.teacher?.id ?? teacherId, worksheet: next.id, view: nextView, section: "worksheets" });
  }, [go, teacherId]);
  const setView = (view: View) => go({ ...place, view }, true);
  const setSection = (section: Section) => go({ ...place, section }, true);

  const graph = place.view === "graph";
  // The graph wants the width: the teacher list folds away there until asked for.
  const wide = graph && !teachersShown;
  const recordError = teacherRecord.error ?? sheetRecord.error;
  const teacher = place.teacher;
  // The worksheet's record says whether it may be downloaded; its teacher's, if loaded, says why not.
  const sheetRefusal = downloadRefusal(sheet?.exportable,
    teacherRecord.value?.id === sheet?.teacher_id ? teacherRecord.value?.consent : undefined);
  return (
    <div className={wide ? "research-layout is-wide" : "research-layout"}>
      <Teachers token={token} chosen={teacherId} select={openTeacher} hidden={wide} reauthenticate={reauthenticate} />
      <main id="research-main">
        {(teacherId !== null || place.worksheet !== null) && (
          <nav className="research-crumbs" aria-label="所在位置">
            <ol>
              <li><button type="button" className="research-link" onClick={() => openTeacher()}>總覽</button></li>
              {teacherId !== null && (
                <li>{place.worksheet === null ? <span aria-current="page">{teacherName}</span> : (
                  <button type="button" className="research-link"
                    onClick={() => openTeacher({ id: teacherId, research_id: teacherName })}>{teacherName}</button>
                )}</li>
              )}
              {place.worksheet !== null && <li><span aria-current="page">{sheetTitle}</span></li>}
            </ol>
          </nav>
        )}
        <div className="research-head">
          <h1>{place.worksheet !== null ? sheetTitle : teacherId !== null ? teacherName : "研究儀表板"}</h1>
          <div className="research-controls">
            {graph && (
              <button type="button" aria-expanded={teachersShown} aria-controls="research-teachers"
                onClick={() => setTeachersShown((shown) => !shown)}>
                {teachersShown ? "收起老師清單" : "老師清單"}
              </button>
            )}
            <ViewSwitch view={place.view} set={setView} />
          </div>
        </div>
        {place.view === "models" ? (
          <ModelComparison token={token} reauthenticate={reauthenticate}
            openWorksheet={(id) => openWorksheet({ id, title: "", teacher: null }, "list")} />
        ) : place.view === "explanations" ? (
          <Explanations token={token} reauthenticate={reauthenticate}
            openWorksheet={(id) => openWorksheet({ id, title: "", teacher: null }, "list")} />
        ) : recordError ? (
          <section className="research-panel">
            <LoadState error={recordError} retry={teacherRecord.error ? teacherRecord.retry : sheetRecord.retry} />
            <button type="button" onClick={() => openTeacher()}>回到總覽</button>
          </section>
        ) : graph ? (
          <ScopedGraph key={scope.kind === "all" ? "all" : `${scope.kind}:${scope.id}`} token={token} scope={scope}
            openTeacher={openTeacher} openWorksheet={openWorksheet} reauthenticate={reauthenticate} />
        ) : place.worksheet !== null ? (
          <section className="research-panel">
            <h2>製作歷程</h2>
            <Timeline key={place.worksheet} token={token} worksheet={place.worksheet} record={sheet}
              refusal={sheetRefusal} reauthenticate={reauthenticate} />
          </section>
        ) : teacher !== null ? (
          <section className="research-panel">
            {teacherRecord.value && <TeacherFacts teacher={teacherRecord.value} />}
            <div className="research-controls" role="group" aria-label="紀錄種類">
              <button type="button" aria-pressed={place.section === "worksheets"}
                onClick={() => setSection("worksheets")}>學習單</button>
              <button type="button" aria-pressed={place.section === "core"}
                onClick={() => setSection("core")}>單元 CoRe 協助</button>
            </div>
            {place.section === "core" ? (
              <>
                {teacherRecord.value && <Download key={`core-${teacher}`} token={token}
                  target={{ kind: "core", teacher }} reauthenticate={reauthenticate}
                  refusal={downloadRefusal(teacherRecord.value.exportable, teacherRecord.value.consent)} />}
                <Core key={teacher} token={token} teacher={teacher} reauthenticate={reauthenticate} />
              </>
            ) : (
              <Worksheets key={teacher} token={token} teacher={teacher} reauthenticate={reauthenticate}
                open={(next) => openWorksheet({ id: next.id, title: next.title, teacher: null }, "list")} />
            )}
          </section>
        ) : summary.value ? <OverviewPanel value={summary.value} /> : <LoadState error={summary.error} retry={summary.retry} />}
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
