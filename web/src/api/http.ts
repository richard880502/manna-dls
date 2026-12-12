import { loadToken } from "../lib/storage";
import type { ApiErrorBody } from "./types";

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

export const SESSION_EXPIRED_MESSAGE = "登入已過期，請重新登入。";

const FALLBACK_MESSAGES: Record<number, string> = {
  400: "送出的資料格式有誤，請檢查後再試一次。",
  401: SESSION_EXPIRED_MESSAGE,
  403: "你沒有權限執行這個動作。",
  404: "找不到這筆資料。",
  409: "資料已被更新，請重新整理後再試一次。",
};

export const NETWORK_ERROR_MESSAGE = "無法連線到伺服器，請確認網路後再試一次。";
const SERVER_ERROR_MESSAGE = "伺服器暫時發生問題，請稍後再試。";

/** Friendly Chinese text for any thrown value. */
export function errorMessage(err: unknown): string {
  if (err instanceof ApiError) return err.message;
  return NETWORK_ERROR_MESSAGE;
}

type UnauthorizedHandler = () => void;
let unauthorizedHandler: UnauthorizedHandler | null = null;

/** Registered by the auth provider: called when an authenticated request returns 401. */
export function setUnauthorizedHandler(handler: UnauthorizedHandler | null): void {
  unauthorizedHandler = handler;
}

interface RequestOptions {
  json?: unknown;
  text?: string;
  contentType?: string;
  /** multipart/form-data (file uploads); the browser sets the boundary header itself. */
  form?: FormData;
  query?: object;
  /** Skip the global 401 handler (used by login and the phone remote). */
  skipAuthHandler?: boolean;
  /** Let a short worksheet activity update finish after the page closes. */
  keepalive?: boolean;
  /** Bearer token to send instead of the teacher's session (phone remote; null = none). */
  token?: string | null;
}

/** Query arrays repeat their key; null, false and empty values are omitted. */
function toQuery(query: object): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined || value === null || value === false || value === "") continue;
    if (Array.isArray(value)) {
      for (const item of value) if (item !== "") params.append(key, String(item));
    } else {
      params.set(key, String(value));
    }
  }
  return params.toString();
}

function buildUrl(path: string, query?: object): string {
  const qs = query && toQuery(query);
  return qs ? `/api${path}?${qs}` : `/api${path}`;
}

function authHeaders(token = loadToken()): Record<string, string> {
  return token ? { Authorization: `Bearer ${token}` } : {};
}

export async function send(path: string, query: object | undefined, init: RequestInit): Promise<Response> {
  try {
    return await fetch(buildUrl(path, query), init);
  } catch {
    throw new ApiError(0, "network", NETWORK_ERROR_MESSAGE);
  }
}

async function readJson(response: Response): Promise<unknown> {
  try {
    const raw = await response.text();
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

async function apiError(response: Response, skipAuthHandler = false): Promise<ApiError> {
  const body = await readJson(response) as Partial<ApiErrorBody> | null;
  if (response.status === 401 && !skipAuthHandler) unauthorizedHandler?.();
  return new ApiError(
    response.status,
    body?.error?.code ?? "internal",
    body?.error?.message || FALLBACK_MESSAGES[response.status] || SERVER_ERROR_MESSAGE,
  );
}

export async function request<T>(method: string, path: string, options: RequestOptions = {}): Promise<T> {
  const headers: Record<string, string> = { ...authHeaders(options.token), Accept: "application/json" };

  let body: string | FormData | undefined;
  if (options.form !== undefined) {
    body = options.form;
  } else if (options.text !== undefined) {
    body = options.text;
    headers["Content-Type"] = options.contentType ?? "text/plain";
  } else if (options.json !== undefined) {
    body = JSON.stringify(options.json);
    headers["Content-Type"] = "application/json";
  }

  const response = await send(path, options.query, {
    method, headers, body, ...(options.keepalive ? { keepalive: true } : {}),
  });
  if (!response.ok) throw await apiError(response, options.skipAuthHandler);
  return await readJson(response) as T;
}

export const get = <T>(path: string, query?: object) => request<T>("GET", path, { query });
export const post = <T>(path: string, json?: unknown) => request<T>("POST", path, { json: json ?? {} });
export const put = <T>(path: string, json: unknown, query?: object) => request<T>("PUT", path, { json, query });
export const del = <T>(path: string) => request<T>("DELETE", path);

export function formOf(fields: Record<string, string | number | undefined>, file: File): FormData {
  const form = new FormData();
  for (const [name, value] of Object.entries(fields)) {
    if (value) form.append(name, String(value));
  }
  form.append("file", file);
  return form;
}

/** The file name of a download: RFC 5987 `filename*` first, then the plain `filename`. */
export function dispositionFilename(header: string | null, fallback: string): string {
  if (!header) return fallback;
  const star = /filename\*\s*=\s*(?:UTF-8|utf-8)''([^;]+)/.exec(header);
  if (star?.[1]) {
    try {
      return decodeURIComponent(star[1].trim());
    } catch {
      // fall through to the plain name
    }
  }
  const plain = /filename\s*=\s*"?([^";]+)"?/.exec(header);
  return plain?.[1]?.trim() || fallback;
}

/** A binary download with the teacher's token. Errors carry the server's JSON message. */
export async function download(
  path: string,
  query: object | undefined,
  fallbackName: string,
  skipAuthHandler = false,
  signal?: AbortSignal,
): Promise<{ blob: Blob; filename: string }> {
  const response = await send(path, query, { method: "GET", headers: authHeaders(), ...(signal ? { signal } : {}) });
  if (!response.ok) throw await apiError(response, skipAuthHandler);
  const blob = await response.blob();
  const filename = dispositionFilename(response.headers?.get?.("Content-Disposition") ?? null, fallbackName);
  return { blob, filename };
}

export async function downloadBlob(path: string, fallbackName: string, signal?: AbortSignal): Promise<Blob> {
  return (await download(path, undefined, fallbackName, false, signal)).blob;
}

export const importCsv = <T>(path: string, csv: string, dryRun = false) =>
  request<T>("POST", path, {
    text: csv,
    contentType: "text/csv",
    query: { dry_run: dryRun },
  });
