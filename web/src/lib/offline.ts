import { ApiError } from "../api/client";

export const offlineConfig = {
  /** How long a slow server is waited for before the copy kept on this device is shown. */
  waitMs: 4_000,
  /** How often the server is tried again while the app runs on that copy. */
  retryMs: 30_000,
};

/** No answer, or a server that cannot answer: not a decision about this account or this record. */
export function isUnreachable(err: unknown): boolean {
  return !(err instanceof ApiError) || err.status === 0 || err.status >= 500;
}
