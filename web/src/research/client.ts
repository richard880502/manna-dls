import type { Graph } from "./graphModel";

export type GraphScope = { kind: "all" } | { kind: "teacher" | "worksheet"; id: number };

export interface Session { research_id: string; expires_at: string }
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
  const result = await fetch(`/api${path}`, { ...init, headers, cache: "no-store" });
  if (!result.ok) {
    const body = await result.json().catch(() => null) as { error?: { message?: string } } | null;
    throw new RequestError(result.status, body?.error?.message ?? "讀取研究資料失敗。");
  }
  return result;
}

async function get<T>(path: string, token: string, signal?: AbortSignal): Promise<T> {
  return (await response(`/research${path}`, token, { signal })).json() as Promise<T>;
}

/** Hands a file to the browser's download. */
export function saveBlob(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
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
};
