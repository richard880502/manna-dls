import type {
  DraftBlockEdit,
  DraftConversion,
  DraftDecision,
  DraftReview,
  DraftReviewCreate,
  DraftSummary,
  DraftVersion,
} from "./types";
import { get, post, put } from "./http";

export const draftReviewsApi = {
  draftReviews: {
    list: () => get<DraftSummary[]>("/draft-reviews"),
    create: (body: DraftReviewCreate) => post<{ id: number }>("/draft-reviews", body),
    get: (id: number, versionNo?: number, checkId?: number) =>
      get<DraftReview>(`/draft-reviews/${id}`, { version_no: versionNo, check_id: checkId }),
    save: (id: number, version_no: number, blocks: DraftBlockEdit[]) =>
      post<DraftVersion>(`/draft-reviews/${id}/versions`, { version_no, blocks }),
    check: (id: number, version_no: number) =>
      post<{ id: number }>(`/draft-reviews/${id}/checks`, { version_no }),
    decide: (id: number, checkId: number, { item_id, ...decision }: DraftDecision) =>
      put<DraftDecision>(`/draft-reviews/${id}/checks/${checkId}/decisions/${item_id}`, decision),
    revisionHelp: (id: number, version_no: number, checkId: number, itemId: string, mode: "direction" | "manna") =>
      post<{ direction: string | null }>(`/draft-reviews/${id}/checks/${checkId}/revision-help/${itemId}`, { version_no, mode }),
    convert: (id: number, version_no: number) =>
      post<DraftConversion>(`/draft-reviews/${id}/convert`, { version_no }),
  },
};
