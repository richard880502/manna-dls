import type { CoreChanges, CoreRevision, RevisionCompleteRequest, RevisionDraftRequest } from "./types";
import { get, post, put } from "./http";

export const coreRevisionApi = {
  getCoreRevision: (unitId: number) => get<CoreRevision>(`/units/${unitId}/core/revision`),
  startCoreRevision: (unitId: number) => post<CoreRevision>(`/units/${unitId}/core/revision`),
  saveCoreRevisionDraft: (unitId: number, body: RevisionDraftRequest) =>
    put<CoreRevision>(`/units/${unitId}/core/revision/draft`, body),
  completeCoreRevision: (unitId: number, body: RevisionCompleteRequest) =>
    post<CoreRevision>(`/units/${unitId}/core/revision/complete`, body),
  getCoreChanges: (unitId: number, from?: string) =>
    get<CoreChanges>(`/units/${unitId}/core/changes`, from ? { from } : undefined),
};
