import type { RunDetail } from "../api/types";
import { RUN_SNAPSHOT_PREFIX, readJson, storedKeys, writeJson, writeStored } from "./storage";

// The run console opens from this when the network is gone: each lesson in progress as this
// device last saw it. Only what the console shows is kept (no lesson plan, no paired phones),
// an ended lesson is forgotten, and only the last few lessons are kept: a lesson ended on
// another device would otherwise stay for good, taking the room the unsent bookmarks need.

/** Lessons kept: the one on screen and the one before it. */
const KEPT = 2;

export function saveRunSnapshot(run: RunDetail): void {
  if (run.ended_at !== null) {
    removeRunSnapshot(run.id);
    return;
  }
  const key = RUN_SNAPSHOT_PREFIX + run.id;
  // The older copies go first, so their room is there for this one.
  storedKeys(RUN_SNAPSHOT_PREFIX)
    .filter((other) => other !== key)
    .sort((a, b) => savedAt(b) - savedAt(a))
    .slice(KEPT - 1)
    .forEach((old) => writeStored(old, null));
  writeJson(key, { ...run, plan: null, remotes: [], saved_at: Date.now() });
}

export function removeRunSnapshot(runId: number): void {
  writeStored(RUN_SNAPSHOT_PREFIX + runId, null);
}

function savedAt(key: string): number {
  const value = readJson(key) as { saved_at?: unknown } | null;
  return typeof value?.saved_at === "number" ? value.saved_at : 0;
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
