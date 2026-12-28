import { send } from "../api/http";
import { saveBlob } from "../lib/download";
import type { Graph } from "./graphModel";

export type GraphScope = { kind: "all" } | { kind: "teacher" | "worksheet"; id: number };

export interface Session { research_id: string; expires_at: string }
/** #710: a teacher's answer to the 研究說明; pending until they answer. */
export type Consent = "pending" | "agreed" | "declined";
export interface Teacher {
  id: number;
  research_id: string;
  school_track: string;
  worksheet_count: number;
  /** P1 (#287) from the latest preferences; null until a start year is given. */
  teaching_start_year?: number | null;
  teaching_break_years?: number | null;
  experience_years?: number | null;
  exp_talis?: string | null;
  exp_vitae?: string | null;
  exp_10yr?: string | null;
  /** The question-set-1 bracket while no start year is given. */
  experience_legacy?: string | null;
  /** #710: their latest answer, when, and to which version of the 研究說明. */
  consent?: Consent;
  consent_at?: string | null;
  consent_version?: number | null;
  /** #710: whether research exports may hold their records; missing (an older server) means yes. */
  exportable?: boolean;
}
export interface Worksheet {
  id: number;
  title: string;
  entry: string;
  prep_entry: string | null;
  has_template: boolean;
  created_at: string;
  deleted_at: string | null;
  version_count: number;
  model_count: number;
  estimated_model_count: number;
}
/** One worksheet read on its own: its list row and its teacher's research ID. */
export interface WorksheetRecord extends Worksheet {
  teacher_id: number;
  teacher_research_id: string | null;
  /** #710: its teacher's. */
  exportable?: boolean;
}
export interface Overview {
  teachers: number;
  worksheets: number;
  model_calls: number;
  estimated_calls: number;
  adopted: number;
  reviewed: number;
  entries: Record<string, number>;
}
export interface Entry {
  kind: string;
  event_id: number;
  created_at: string;
  label: string;
  estimated: boolean;
}
export interface Detail extends Entry { details: Record<string, unknown> }
export interface CoreAssist {
  id: number;
  unit_id: number;
  unit_title: string;
  question_id: string;
  level: number;
  continued: boolean | null;
  created_at: string;
  status: string | null;
}
export interface Page<T> { items: T[]; next_offset: number | null }
/** The largest page the research API serves. */
export const PAGE_SIZE = 100;
/** A whole list, read page by page up to `cap` items; `more` says it stopped there. */
export interface Collected<T> { items: T[]; more: boolean }

/** Reads every page of a list (search, sorting and grouping need all of it), up to `cap` items. */
export async function collect<T>(load: (offset: number) => Promise<Page<T>>, cap = 3000): Promise<Collected<T>> {
  const items: T[] = [];
  let offset: number | null = 0;
  while (offset !== null && items.length < cap) {
    const page: Page<T> = await load(offset);
    items.push(...page.items);
    offset = page.next_offset;
  }
  return { items: items.slice(0, cap), more: offset !== null || items.length > cap };
}
export type Format = "csv" | "xlsx" | "jsonl";
/** #286: the CoRe export has no XLSX. */
export type CoreFormat = "csv" | "jsonl";

export class RequestError extends Error {
  constructor(readonly status: number, message: string) { super(message); }
}

async function response(path: string, token: string | null, init?: RequestInit): Promise<Response> {
  const headers = new Headers(init?.headers);
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const result = await send(path, undefined, { ...init, headers, cache: "no-store" });
  if (!result.ok) {
    const body = await result.json().catch(() => null) as { error?: { message?: string } } | null;
    throw new RequestError(result.status, body?.error?.message ?? "讀取研究資料失敗。");
  }
  return result;
}

async function get<T>(path: string, token: string, signal?: AbortSignal): Promise<T> {
  return (await response(`/research${path}`, token, { signal })).json() as Promise<T>;
}

/** Saves an export file and reports the paging and checksum headers the server sent. */
async function save(file: Response, name: string) {
  const next = file.headers.get("x-next-offset");
  const checksum = file.headers.get("x-content-sha256");
  saveBlob(await file.blob(), name);
  return { next: next === null ? null : Number(next), checksum };
}

/** What a graph download's log row records besides who and when (#366, part 3). */
export interface GraphExport {
  format: "svg" | "png";
  sha256: string;
  nodes: number;
  edges: number;
  filters: Record<string, unknown>;
}

/** #617: the blind comparison's filters, as the API takes them. */
export interface BlindFilters {
  result_kind?: string | null;
  school_track?: string | null;
  include_staff?: boolean;
}
/** #617: one blind round and the models it compared. */
export interface BlindRoundSummary {
  id: number;
  started_at: string;
  ended_at: string | null;
  models: { id: number; provider: string; model: string; weight: number; stopped_at: string | null }[];
}
/** #617: every number the 模型比較 page shows for one model. */
export interface BlindModelStats {
  model_id: number;
  provider: string;
  model: string;
  weight: number;
  stopped_at: string | null;
  teachers: number;
  sessions: number;
  results: number;
  done: number;
  failed_rate: number | null;
  timeout_rate: number | null;
  wait_median_secs: number | null;
  wait_p95_secs: number | null;
  tokens: number;
  ratings: number;
  rated_teachers: number;
  score_mean: number | null;
  score_teacher_mean: number | null;
  score_counts: number[];
  answer_rate: number | null;
  reasons: Record<string, number>;
  thumbs_up: number;
  thumbs_down: number;
  export_rate: number | null;
  edits_per_result: number | null;
  enough: boolean;
  mismatched: number;
}
/** #617: one round's comparison, with the filters the server applied. */
export interface BlindCompare {
  round: BlindRoundSummary;
  filters: { result_kind: string | null; school_track: string | null; include_staff: boolean };
  tracks: string[];
  models: BlindModelStats[];
  /** #710: rows the CSV leaves out because their teachers have not agreed. */
  not_exported?: number;
}
/** #617: one teacher's comment on one result turn. */
export interface BlindComment {
  turn_id: number;
  research_id: string;
  score: number;
  reasons: string[];
  comment: string;
  worksheet_id: number | null;
  rated_at: string;
}

/** #713: whether an adopted 大題 came with an explanation in its author's words, and whether it was opened. */
export type AdoptionState = "none" | "unopened" | "opened";
/** #713: one 大題 a teacher adopted from another teacher. */
export interface Adoption {
  id: number;
  adopter_research_id: string;
  adopter_exportable: boolean;
  author_research_id: string;
  author_exportable: boolean;
  copy_id: number;
  /** The block of the copy, and its title when it was adopted. */
  block_id: string;
  block_title: string | null;
  source_id: number;
  source_title: string;
  source_version_no: number;
  source_block_id: string;
  process_version_no: number | null;
  items_available: number;
  own_items_available: number;
  state: AdoptionState;
  adopted_at: string;
  first_opened_at: string | null;
}
/** #713: every adoption counted, whatever page or state is asked for. */
export interface AdoptionSummary {
  adoptions: number;
  none: number;
  unopened: number;
  opened: number;
  /** opened ÷ (unopened + opened); null when there was no explanation at all. */
  open_rate: number | null;
}
/** #713: a record of the author's that could be opened at adoption, with the text of that time. */
export interface AdoptionItem {
  item_id: number;
  group_label: string;
  label: string;
  /** The author's own words; false for a reply of Manna or a version of the worksheet. */
  own: boolean;
  parts: { block_id: string | null; heading: string | null; text: string }[];
}
/** #713: a later version of the copy that changed the 大題. */
export interface AdoptionEdit {
  version_no: number;
  cause: string;
  at: string;
  /** Manna adapted it by itself after 挑大題. */
  automatic: boolean;
  before: Record<string, unknown> | null;
  after: Record<string, unknown> | null;
  /** null when the explanation was never opened. */
  after_opening: boolean | null;
}
/** #713: what the adopting teacher wrote later; `reason` is the option picked on a decision. */
export interface AdoptionWords {
  source: "comment" | "block_request" | "decision" | "chat";
  whole_worksheet: boolean;
  at: string;
  reason: string | null;
  text: string;
  after_opening: boolean | null;
}
export interface AdoptionDetail extends Adoption {
  items: AdoptionItem[];
  edits: AdoptionEdit[];
  words: AdoptionWords[];
  /** 「待判讀」 or 「不適用」: never decided by the system. */
  reason_reuse: string;
}

/** The query the blind comparison endpoints share: the filters, and whether comments come along. */
function blindQuery(filters: BlindFilters, comments = false): string {
  const query = new URLSearchParams();
  if (filters.result_kind) query.set("result_kind", filters.result_kind);
  if (filters.school_track) query.set("school_track", filters.school_track);
  if (filters.include_staff) query.set("include_staff", "true");
  if (comments) query.set("comments", "true");
  const text = query.toString();
  return text ? `?${text}` : "";
}

export const research = {
  /** Whether Google sign-in is on (no sign-in needed); null when the server has no such endpoint. */
  authConfig: async (): Promise<{ google: boolean } | null> => {
    try {
      return await (await response("/auth/config", null)).json() as { google: boolean };
    } catch {
      return null;
    }
  },
  session: (token: string, signal?: AbortSignal) => get<Session>("/session", token, signal),
  overview: (token: string, signal?: AbortSignal) => get<Overview>("/overview", token, signal),
  teachers: (token: string, offset: number, signal?: AbortSignal) =>
    get<Page<Teacher>>(`/teachers?offset=${offset}&limit=${PAGE_SIZE}`, token, signal),
  teacher: (token: string, teacher: number, signal?: AbortSignal) => get<Teacher>(`/teachers/${teacher}`, token, signal),
  worksheets: (token: string, teacher: number, offset: number, signal?: AbortSignal) =>
    get<Page<Worksheet>>(`/teachers/${teacher}/worksheets?offset=${offset}&limit=${PAGE_SIZE}`, token, signal),
  worksheet: (token: string, worksheet: number, signal?: AbortSignal) =>
    get<WorksheetRecord>(`/worksheets/${worksheet}`, token, signal),
  core: (token: string, teacher: number, offset: number, signal?: AbortSignal) =>
    get<Page<CoreAssist>>(`/teachers/${teacher}/core-assists?offset=${offset}`, token, signal),
  coreDetail: (token: string, teacher: number, id: number, signal?: AbortSignal) =>
    get<Record<string, unknown>>(`/teachers/${teacher}/core-assists/${id}`, token, signal),
  /** Everything, one teacher and what is one edge away, or one worksheet's line (#366). */
  graph: (token: string, scope: GraphScope, signal?: AbortSignal) => get<Graph>(
    scope.kind === "all" ? "/graph?scope=all" : `/graph?scope=${scope.kind}&id=${scope.id}`, token, signal),
  /** Logs a graph picture the browser is about to save; the file is saved only after this. */
  graphExport: async (token: string, scope: GraphScope, file: GraphExport) => (await response(
    "/research/graph/exports", token, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(scope.kind === "all" ? { scope: "all", ...file } : { scope: scope.kind, id: scope.id, ...file }),
    },
  )).json() as Promise<{ id: number }>,
  timeline: (token: string, worksheet: number, offset: number, signal?: AbortSignal) =>
    get<Page<Entry>>(`/worksheets/${worksheet}/timeline?offset=${offset}&limit=${PAGE_SIZE}`, token, signal),
  detail: (token: string, worksheet: number, entry: Entry, signal?: AbortSignal) =>
    get<Detail>(`/worksheets/${worksheet}/events/${encodeURIComponent(entry.kind)}/${entry.event_id}`, token, signal),
  download: async (token: string, worksheet: number, format: Format, offset: number, limit: number) =>
    save(await response(
      `/research/worksheets/${worksheet}/export?format=${format}&offset=${offset}&limit=${limit}`, token,
    ), `worksheet-${worksheet}-${offset}.${format}`),
  coreDownload: async (token: string, teacher: number, format: CoreFormat, offset: number, limit: number) =>
    save(await response(
      `/research/teachers/${teacher}/core-export?format=${format}&offset=${offset}&limit=${limit}`, token,
    ), `core-${teacher}-${offset}.${format}`),
  /** #713: a page of adoptions (newest first), of one state or all, with the numbers over every one. */
  explanations: (token: string, state: AdoptionState | null, offset: number, limit: number, signal?: AbortSignal) =>
    get<Page<Adoption> & { summary: AdoptionSummary }>(
      `/explanations?${state ? `state=${state}&` : ""}offset=${offset}&limit=${limit}`, token, signal),
  explanation: (token: string, id: number, signal?: AbortSignal) =>
    get<AdoptionDetail>(`/explanations/${id}`, token, signal),
  explanationsDownload: async (token: string, format: Format, offset: number, limit: number) =>
    save(await response(
      `/research/explanations/export?format=${format}&offset=${offset}&limit=${limit}`, token,
    ), `explanations-${offset}.${format}`),
  /** #617: the blind rounds, newest first. */
  blindRounds: (token: string, signal?: AbortSignal) => get<BlindRoundSummary[]>("/blind/rounds", token, signal),
  /** #617: one round's models compared, with the filters applied. */
  blindCompare: (token: string, round: number, filters: BlindFilters, signal?: AbortSignal) =>
    get<BlindCompare>(`/blind/rounds/${round}${blindQuery(filters)}`, token, signal),
  /** #617: the teachers' comments on one model's results. */
  blindComments: (token: string, round: number, model: number, filters: BlindFilters, signal?: AbortSignal) =>
    get<BlindComment[]>(`/blind/rounds/${round}/models/${model}/comments${blindQuery(filters)}`, token, signal),
  /** #617: the round's results as a CSV file (with comments only when asked for). */
  blindExport: async (token: string, round: number, filters: BlindFilters, comments: boolean) =>
    save(await response(
      `/research/blind/rounds/${round}/export${blindQuery(filters, comments)}`, token,
    ), `blind-round-${round}.csv`),
};
