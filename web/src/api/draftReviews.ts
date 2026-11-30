import type { MaterialChoice } from "../components/material/MaterialChooser";

export const DRAFT_REVIEW_TITLE = "我已有初稿，請 Manna 檢核";

export interface DraftReviewStart {
  article: MaterialChoice | null;
  paragraphIds?: string[] | null;
}

interface PastedText {
  title: string;
  text: string;
}

export type DraftReviewCreate = (
  | { material_id: number; paragraph_ids?: string[] }
  | { material: PastedText }
) & (
  | { source_material_id: number }
  | { draft: PastedText }
) & { unit_id: number | null };

export interface DraftSummary {
  id: number;
  title: string;
  created_at: string;
}

export interface DraftVersion {
  version_no: number;
  created_at: string;
}

export interface DraftBlock {
  text: string;
  page: number | null;
}

export interface DraftBlockEdit {
  text: string;
  from: number | null;
}

export interface DraftEvidence {
  block: string;
  line: number;
  page: number | null;
  quote: string;
}

/**
 * Where the check suggests the teacher make the change: in a block, or in a new block before or
 * after one. Only a position (the check never writes the text); null when met, and on checks made
 * before positions were asked for.
 */
export interface DraftFixAt {
  block: string;
  place: "in" | "before" | "after";
}

export interface DraftCheckItem {
  id: string;
  rating: "met" | "partial" | "not_seen";
  evidence: DraftEvidence[];
  gap: string;
  fix_at: DraftFixAt | null;
}

export interface DraftCriterion {
  id: string;
  name: string;
  question: string;
  scope: "page" | "partial" | "classroom";
  note: string;
}

export interface DraftCheckSummary {
  id: number;
  version_no: number;
  status: "running" | "done" | "failed";
  created_at: string;
}

export interface DraftDecision {
  item_id: string;
  choice: "revise" | "keep" | "not_applicable";
  reason: string;
}

export interface DraftReview {
  id: number;
  title: string;
  unit_id: number | null;
  source_material_id: number | null;
  passage_title: string;
  version_no: number;
  versions: DraftVersion[];
  blocks: DraftBlock[];
  checks: DraftCheckSummary[];
  check: null | Pick<DraftCheckSummary, "id" | "status"> & {
    error: string | null;
    core_used: boolean;
    items: DraftCheckItem[];
  };
  decisions: DraftDecision[];
  worksheet_id: number | null;
  items: DraftCriterion[];
}
