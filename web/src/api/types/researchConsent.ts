/** 研究說明: a published version; none is ever changed. Plain text; line breaks are meant. */
export interface ResearchStatement {
  version_no: number;
  body: string;
  published_at: string;
}

/** `pending`: not asked yet, or asked and not answered. */
export type ResearchConsentStatus = "pending" | "agreed" | "declined";

/** `GET`／`PUT /api/me/research-consent`. */
export interface MyResearchConsent {
  status: ResearchConsentStatus;
  decided_at: string | null;
  /** The version she decided on. */
  version_no: number | null;
  /** The version published now; null until the first one (then nobody is asked). */
  statement: ResearchStatement | null;
}

export interface ResearchConsentDecision {
  agreed: boolean;
  /** The version she was shown. */
  version_no: number;
}

/** `GET /api/admin/research-statements`: newest first, and how the accounts have decided. */
export interface AdminResearchStatements {
  items: (ResearchStatement & { published_by: string })[];
  counts: Record<ResearchConsentStatus, number>;
}
