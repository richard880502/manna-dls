/** 關於我: the teacher's own labels (shown only to her), at most MAX_TAGS. */
export interface TeacherTag {
  id: number;
  label: string;
}

export const MAX_TAGS = 4;
export const MAX_TAG_CHARS = 12;

export type SearchKind = "unit" | "worksheet" | "prep_session" | "material" | "template";

/** What tells two worksheets of the same title apart (#546). */
export interface SearchWorksheetFacts {
  /** "worksheet" | "comprehension" | "tiered" */
  output: string;
  /** The newest version; null before the first one. */
  version_no: number | null;
  /** The prep conversation it was made in (seq: its turn number) or opened in (seq null). */
  prep?: { session_id: number; title: string; seq: number | null };
}

/** One result of the ⌘K search (GET /api/search). */
export interface SearchItem {
  kind: SearchKind;
  id: number;
  title: string;
  snippet?: string;
  url: string;
  updated_at: string;
  /** What tells two worksheets of the same title apart; worksheet results only (#546). */
  worksheet?: SearchWorksheetFacts;
}
