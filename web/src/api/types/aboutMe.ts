/** 關於我: the teacher's own labels (shown only to her), at most MAX_TAGS. */
export interface TeacherTag {
  id: number;
  label: string;
}

export const MAX_TAGS = 4;
export const MAX_TAG_CHARS = 12;

export type SearchKind = "unit" | "worksheet" | "prep_session" | "material" | "template";

/** One result of the ⌘K search (GET /api/search). */
export interface SearchItem {
  kind: SearchKind;
  id: number;
  title: string;
  snippet?: string;
  url: string;
  updated_at: string;
}
