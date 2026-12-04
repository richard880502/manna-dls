import type { CoreVersion, QuestionId } from "./classes";

/** One run of text in a character diff; `added` is the text the teacher newly wrote. */
export interface DiffSegment {
  text: string;
  kind: "same" | "added" | "removed";
}

export interface RevisionBookmark {
  event_id: number;
  run_id: number;
  run_date: string;
  lesson_title: string;
  note: string;
}

export interface RevisionLink {
  focus_id: number;
  question_id: QuestionId;
  record_event_id: number;
}

export interface RevisionVersion extends CoreVersion {
  headline: string;
  headline_skipped: boolean | null;
}

/** GET/POST /api/units/{id}/core/revision (also the draft and complete replies). */
export interface CoreRevision {
  status: "none" | "draft" | "completed";
  version: RevisionVersion | null;
  /** Pre-teaching answer of each question, by revision focus id. */
  before: Record<string, Partial<Record<QuestionId, string>>>;
  bookmarks: RevisionBookmark[];
  links: RevisionLink[];
}

export interface RevisionDraftRequest {
  focuses: import("./classes").CoreDraftRequest["focuses"];
  links: RevisionLink[];
}

export interface RevisionCompleteRequest {
  headline?: string;
  skipped?: boolean;
}

/** The ticked ⚠️ bookmark of a changed question; absent when the teacher did not tick one. */
export interface GrowthLink {
  run_id: number;
  event_id: number;
  run_date: string;
}

/** The home page's 「你多想到了這些」 (never a score, a percentage or 進步). */
export interface Growth {
  unit_id: number;
  unit_title: string;
  version_id: number;
  completed_at: string;
  /** The teacher's own sentence; the question prompt when they wrote none. */
  headline: string;
  headline_written: boolean;
  question_id: QuestionId;
  prompt: string;
  before: string;
  /** 下次再教, as `same` and `added` segments. */
  after: DiffSegment[];
  link: GrowthLink | null;
  other_changes: number;
}

export interface ChangedCell {
  focus_id: number;
  focus_position: number;
  big_idea: string;
  question_id: QuestionId;
  prompt: string;
  before: string;
  after: string;
  added_chars: number;
  removed_chars: number;
  before_segments: DiffSegment[];
  after_segments: DiffSegment[];
  link: GrowthLink | null;
}

/** GET /api/units/{id}/core/changes */
export interface CoreChanges {
  version_id: number;
  completed_at: string | null;
  headline: string;
  cells: ChangedCell[];
}
