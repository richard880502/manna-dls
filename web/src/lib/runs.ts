import { ApiError, api } from "../api/client";
import { elapsed } from "./time";

/**
 * 開始本節課 in `classId` (omitted: the server picks the unit's only class, or none). If the
 * lesson already has an open run in that class (409), returns that one instead.
 */
export async function startOrResumeRun(lessonId: number, classId?: number | null): Promise<number> {
  try {
    return (await api.startRun(lessonId, classId)).id;
  } catch (err) {
    if (err instanceof ApiError && err.status === 409) {
      const open = (await api.listLessonRuns(lessonId)).find(
        (r) => r.ended_at === null && (!classId || r.class_id === classId),
      );
      if (open) return open.id;
    }
    throw err;
  }
}

/** Scope of the device-side queue for a run (shared by the console, PiP and review page). */
export const RUN_SCOPE_PREFIX = "run:";
export const runQueueScope = (runId: number) => `${RUN_SCOPE_PREFIX}${runId}`;

/** The effective end time, including a deadline reached while the device was offline. */
export function runEndedAt(
  run: { ended_at?: string | null; auto_end_at?: string | null },
  now: number,
): string | null {
  return run.ended_at ?? (run.auto_end_at && Date.parse(run.auto_end_at) <= now ? run.auto_end_at : null);
}

/** Minutes and seconds on the classroom clock, with hours for older, longer runs. */
export function runTime(ms: number): string {
  const formatted = elapsed(Number.isFinite(ms) ? ms : 0);
  return formatted.startsWith("00:") ? formatted.slice(3) : formatted;
}
