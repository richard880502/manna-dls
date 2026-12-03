import type { RunDetail } from "../api/types";
import { RUN_SNAPSHOT_PREFIX, readJson, storedKeys, writeJson, writeStored } from "./storage";

// The run console opens from this when the network is gone: each lesson in progress as this
// device last saw it. Only what the console shows is kept (no lesson plan, no paired phones),
// and an ended lesson is forgotten.

export function saveRunSnapshot(run: RunDetail): void {
  if (run.ended_at !== null) removeRunSnapshot(run.id);
  else writeJson(RUN_SNAPSHOT_PREFIX + run.id, { ...run, plan: null, remotes: [] });
}

export function removeRunSnapshot(runId: number): void {
  writeStored(RUN_SNAPSHOT_PREFIX + runId, null);
}

function parse(value: unknown): RunDetail | null {
  const run = value as Partial<RunDetail> | null;
  return run && typeof run.id === "number" && typeof run.started_at === "string" && Array.isArray(run.events)
    ? (run as RunDetail)
    : null;
}

export function loadRunSnapshot(runId: number): RunDetail | null {
  return parse(readJson(RUN_SNAPSHOT_PREFIX + runId));
}

/** Lessons in progress as far as this device knows, the latest first. */
export function listRunSnapshots(): RunDetail[] {
  return storedKeys(RUN_SNAPSHOT_PREFIX)
    .map((key) => parse(readJson(key)))
    .filter((run): run is RunDetail => run !== null)
    .sort((a, b) => b.started_at.localeCompare(a.started_at));
}
