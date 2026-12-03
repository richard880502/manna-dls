import type { JobStatus } from "./common";
import type { MaterialChoice } from "./materials";
import type { SiopCheckItem, SiopRating } from "./siop";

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
  /** The newest worksheet this draft was turned into, while it still exists. */
  worksheet_id: number | null;
}

/** On a worksheet made by 「轉入學習單」: the draft review it came from. */
export interface WorksheetDraftReview {
  review_id: number;
  /** The version whose blocks became the worksheet's blocks `b1…bn` (A ↔ b1, B ↔ b2, …). */
  version_no: number;
  title: string;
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
  /** Only on a check shown on a later version: the quoted line is no longer at that place. */
  changed?: boolean;
  /** Only on a check shown on a later version: the block it was in has been removed. */
  gone?: boolean;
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
  rating: SiopRating;
  evidence: DraftEvidence[];
  gap: string;
  fix_at: DraftFixAt | null;
}

export type DraftCriterion = Pick<SiopCheckItem, "id" | "name" | "question" | "scope" | "note">;

export interface DraftCheckSummary {
  id: number;
  version_no: number;
  status: JobStatus;
  created_at: string;
}

export interface DraftDecision {
  item_id: string;
  choice: "revise" | "keep" | "not_applicable";
  reason: string;
}

export interface DraftConversion {
  worksheet_id: number;
  version_no: number;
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
  /** `check.version_no` is the version the check read; later than that, the positions are mapped onto `version_no`. */
  check: null | Pick<DraftCheckSummary, "id" | "status" | "version_no"> & {
    error: string | null;
    core_used: boolean;
    items: DraftCheckItem[];
  };
  decisions: DraftDecision[];
  worksheet_id: number | null;
  /** The newest converted draft version whose worksheet still exists. */
  latest_conversion?: DraftConversion | null;
  /** 上傳的 PDF 可能讀漏、或改用檔案裡的文字分區塊時，給教師的一句話；其他時候省略 */
  notice?: string;
  items: DraftCriterion[];
}
