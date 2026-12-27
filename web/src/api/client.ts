import type {
  AdminLibraryList,
  AdminLibraryMaterial,
  AdminLibraryMaterialRow,
  AdminLibraryQuery,
  AdminLibraryTemplate,
  AdminLibraryTemplateRow,
  AdminLibraryUpdate,
  AdminLibraryUploadFields,
  PairResponse,
  RecordOp,
  RemoteRun,
  SyncResponse,
} from "./types";
import { del, formOf, get, post, request } from "./http";
import { authApi } from "./auth";
import { aboutMeApi } from "./aboutMe";
import { homeApi } from "./home";
import { notificationsApi } from "./notifications";
import { announcementsApi } from "./announcements";
import { researchConsentApi } from "./researchConsent";
import { draftReviewsApi } from "./draftReviews";
import { memoryApi } from "./memory";
import { communityApi } from "./community";
import { preferencesApi } from "./preferences";
import { classesApi } from "./classes";
import { coreRevisionApi } from "./coreRevision";
import { sopApi } from "./sop";
import { worksheetApi } from "./worksheet";
import { worksheetRevisionsApi } from "./worksheetRevisions";
import { worksheetVocabularyApi } from "./worksheetVocabulary";
import { worksheetVersionsApi } from "./worksheetVersions";
import { worksheetRequestsApi } from "./worksheetRequests";
import { prepApi } from "./prep";
import { siopApi } from "./siop";
import { worksheetTemplatesApi } from "./worksheetTemplates";
import { materialsApi } from "./materials";
import { teachingApi } from "./teaching";
import { knowledgeApi } from "./knowledge";
import { adminApi } from "./admin";

export {
  ApiError,
  dispositionFilename,
  errorMessage,
  NETWORK_ERROR_MESSAGE,
  SESSION_EXPIRED_MESSAGE,
  setUnauthorizedHandler,
} from "./http";

export const api = {
  ...authApi,
  ...aboutMeApi,
  ...homeApi,
  ...notificationsApi,
  ...announcementsApi,
  ...researchConsentApi,
  ...draftReviewsApi,
  ...memoryApi,
  ...communityApi,
  ...preferencesApi,
  ...classesApi,
  ...coreRevisionApi,
  ...sopApi,
  ...worksheetApi,
  ...worksheetRevisionsApi,
  ...worksheetVocabularyApi,
  ...worksheetVersionsApi,
  ...worksheetRequestsApi,
  ...prepApi,
  ...siopApi,
  ...worksheetTemplatesApi,
  ...materialsApi,
  ...teachingApi,
  ...knowledgeApi,
  ...adminApi,
};

/** Phone remote: sends its run-scoped token (never the teacher session) and never logs anyone out. */
export const remoteApi = {
  pair: (code: string, deviceType: string) =>
    request<PairResponse>("POST", "/remote/pair", {
      json: { code, device_type: deviceType },
      token: null,
      skipAuthHandler: true,
    }),
  getRun: (token: string) => request<RemoteRun>("GET", "/remote/run", { token, skipAuthHandler: true }),
  sync: (token: string, ops: RecordOp[]) =>
    request<SyncResponse>("POST", "/remote/events/sync", { json: { ops }, token, skipAuthHandler: true }),
};

// =============================================================================================
// 教材與範本管理（admin library）— agent F2. ManageKnowledge only; others get 403.
// docs/API.md「Phase 2.9：教材參考、我的教材、學習單範本」, "Admin APIs".
// =============================================================================================

/** Multipart body of an admin upload: the fields first, then the file (as the teacher upload). */
function adminLibraryForm(file: File, fields: AdminLibraryUploadFields): FormData {
  const { title, category, tags, source_note } = fields;
  return formOf({ title, category, tags: tags?.join(","), source_note }, file);
}

export const adminLibraryApi = {
  listMaterials: (query: AdminLibraryQuery = {}) =>
    get<AdminLibraryList<AdminLibraryMaterialRow>>("/admin/library", { kind: "materials", ...query }),
  listTemplates: (query: AdminLibraryQuery = {}) =>
    get<AdminLibraryList<AdminLibraryTemplateRow>>("/admin/library", { kind: "templates", ...query }),
  /** A platform material (purpose material), extracted as a teacher upload is. */
  uploadMaterial: (file: File, fields: AdminLibraryUploadFields) =>
    request<AdminLibraryMaterial>("POST", "/admin/library", { form: adminLibraryForm(file, fields) }),
  /** A platform sample and its template; the template comes back with status extracting. */
  uploadTemplate: (file: File, fields: AdminLibraryUploadFields) =>
    request<AdminLibraryTemplate>("POST", "/admin/library/templates", { form: adminLibraryForm(file, fields) }),
  updateMaterial: (id: number, body: AdminLibraryUpdate) =>
    request<AdminLibraryMaterial>("PATCH", `/admin/library/${id}`, { json: body }),
  updateTemplate: (id: number, body: AdminLibraryUpdate) =>
    request<AdminLibraryTemplate>("PATCH", `/admin/library/templates/${id}`, { json: body }),
  /** Hard delete; a template made from it keeps working (its source_material becomes null). */
  deleteMaterial: (id: number) => del<unknown>(`/admin/library/${id}`),
  deleteTemplate: (id: number) => del<unknown>(`/admin/library/templates/${id}`),
  retryTemplate: (id: number) => post<AdminLibraryTemplate>(`/admin/library/templates/${id}/retry`),
};
