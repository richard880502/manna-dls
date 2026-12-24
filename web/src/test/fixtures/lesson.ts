import type { LessonRun, RunDetail, SopContent, SopState } from "../../api/types";
import { emptyContent } from "../../lib/sop";
import type { MockCall } from "../mockApi";

/** A run of lesson 7 that is still going on, in no class. */
export const lessonRun = (overrides: Partial<LessonRun> = {}): LessonRun => ({
  id: 9,
  lesson_id: 7,
  lesson_title: "第 1 課：Not only… but also",
  unit_id: 1,
  unit_title: "倒裝句單元",
  started_at: "2026-11-12T01:00:00Z",
  ended_at: null,
  review_completed_at: null,
  good_count: 0,
  stuck_count: 0,
  class_id: null,
  class_name: null,
  ...overrides,
});

/** A run with nothing recorded, no plan and no remote. */
export const runDetail = (overrides: Partial<RunDetail> = {}): RunDetail => ({
  ...lessonRun(),
  events: [],
  plan: null,
  remotes: [],
  ...overrides,
});

/** The SOP of lesson 7 before anything is written. */
export const lessonSop = (overrides: Partial<SopState> = {}): SopState => ({
  lesson_id: 7,
  version_no: null,
  versions_count: 0,
  saved_at: null,
  material: null,
  content: emptyContent(),
  today_objective: "",
  jobs: { analysis: null, objectives: null },
  ...overrides,
});

/** What the server answers to a save: the content it was sent, as a new version. */
export const savedSop = (call: MockCall) => ({
  version_no: 2,
  versions_count: 2,
  saved_at: "2026-11-14T09:30:00Z",
  content: (call.body as { content: SopContent }).content,
});
