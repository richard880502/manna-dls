import { useEffect, useState } from "react";
import { ApiError, api } from "../api/client";
import { isUnreachable, offlineConfig } from "./offline";
import { pendingScopes, uploadStoredOps } from "./recordQueue";
import { RUN_SCOPE_PREFIX, runQueueScope } from "./runs";

/** What the server has refused: asking again would get the same answer. */
export interface Refusals {
  runs: Set<number>;
  ops: Set<string>;
}

/** A 4xx about this queue (another account's, a deleted run), not about the moment it was sent. */
function isRefusal(err: unknown): boolean {
  return err instanceof ApiError && err.status >= 400 && err.status < 500 && ![401, 408, 429].includes(err.status);
}

let uploading = false;

/** Uploads the bookmarks waiting for every run except the one whose own page is open. */
export async function uploadPendingRuns(openRunId: number | null, refused: Refusals): Promise<void> {
  if (uploading) return;
  uploading = true;
  try {
    for (const scope of pendingScopes(RUN_SCOPE_PREFIX)) {
      const runId = Number(scope.slice(RUN_SCOPE_PREFIX.length));
      if (!Number.isInteger(runId) || runId === openRunId || refused.runs.has(runId)) continue;
      try {
        await uploadStoredOps(runQueueScope(runId), (ops) => api.syncRunEvents(runId, ops), refused.ops);
      } catch (err) {
        // No network: try everything again later. Anything else concerns this run only.
        if (isUnreachable(err)) return;
        if (isRefusal(err)) refused.runs.add(runId);
      }
    }
  } finally {
    uploading = false;
  }
}

/**
 * A run page sends its own bookmarks. This sends the ones left behind when the app was closed
 * offline and reopened somewhere else: on opening, on reconnecting and on coming back.
 */
export function usePendingUploads(pathname: string): void {
  // Kept as long as the signed-in app is open: another account, or a reload, asks afresh.
  const [refused] = useState<Refusals>(() => ({ runs: new Set(), ops: new Set() }));
  useEffect(() => {
    const open = /^\/runs\/(\d+)/.exec(pathname)?.[1];
    const upload = () => void uploadPendingRuns(open ? Number(open) : null, refused);
    const onVisible = () => {
      if (document.visibilityState === "visible") upload();
    };
    upload();
    window.addEventListener("online", upload);
    document.addEventListener("visibilitychange", onVisible);
    const timer = window.setInterval(upload, offlineConfig.retryMs);
    return () => {
      window.removeEventListener("online", upload);
      document.removeEventListener("visibilitychange", onVisible);
      window.clearInterval(timer);
    };
  }, [pathname, refused]);
}
