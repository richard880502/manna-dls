import { useEffect } from "react";
import { api } from "../api/client";
import { isUnreachable, offlineConfig } from "./offline";
import { pendingScopes, uploadStoredOps } from "./recordQueue";
import { RUN_SCOPE_PREFIX, runQueueScope } from "./runs";

let uploading = false;

/** Uploads the bookmarks waiting for every run except the one whose own page is open. */
export async function uploadPendingRuns(openRunId: number | null): Promise<void> {
  if (uploading) return;
  uploading = true;
  try {
    for (const scope of pendingScopes(RUN_SCOPE_PREFIX)) {
      const runId = Number(scope.slice(RUN_SCOPE_PREFIX.length));
      if (!Number.isInteger(runId) || runId === openRunId) continue;
      try {
        await uploadStoredOps(runQueueScope(runId), (ops) => api.syncRunEvents(runId, ops));
      } catch (err) {
        // No network: try everything again later. Anything else concerns this run only.
        if (isUnreachable(err)) return;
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
  useEffect(() => {
    const open = /^\/runs\/(\d+)/.exec(pathname)?.[1];
    const upload = () => void uploadPendingRuns(open ? Number(open) : null);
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
  }, [pathname]);
}
