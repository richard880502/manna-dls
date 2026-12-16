import type {
  AiResult,
  ClassDetail,
  CoreAssistOutput,
  CoreAssistRequest,
  CoreDraftRequest,
  CoreExampleForUnit,
  CoreFollowUp,
  CoreQuestion,
  CoreVersion,
  CreateClassRequest,
  CreateLessonRequest,
  CreateUnitRequest,
  DecisionRequest,
  Lesson,
  LessonDeletePreview,
  LessonDeleted,
  LessonDetail,
  OkResponse,
  QuestionId,
  ScaffoldEventRequest,
  SchoolClass,
  StepwiseLesson,
  Unit,
  UnitDeletePreview,
  UnitDeleted,
  UnitLesson,
  UpdateClassRequest,
  UpdateLessonRequest,
  UpdateUnitRequest,
} from "./types";
import { del, get, post, put } from "./http";

export const classesApi = {
  listUnits: () => get<Unit[]>("/units"),
  createUnit: (body: CreateUnitRequest) => post<Unit>("/units", body),
  getUnit: (unitId: number) => get<Unit>(`/units/${unitId}`),
  updateUnit: (unitId: number, body: UpdateUnitRequest) => put<Unit>(`/units/${unitId}`, body),
  unitDeletePreview: (unitId: number) => get<UnitDeletePreview>(`/units/${unitId}/delete-preview`),
  /** 軟刪除：單元、課例與連到課例的學習單一起從畫面移除，研究紀錄保留 */
  deleteUnit: (unitId: number) => del<UnitDeleted>(`/units/${unitId}`),
  // 班級與備課庫（Phase 1.4）
  listClasses: (includeArchived = false) =>
    get<SchoolClass[]>("/classes", includeArchived ? { include_archived: "true" } : undefined),
  createClass: (body: CreateClassRequest) => post<SchoolClass>("/classes", body),
  getClass: (classId: number) => get<ClassDetail>(`/classes/${classId}`),
  updateClass: (classId: number, body: UpdateClassRequest) => put<SchoolClass>(`/classes/${classId}`, body),
  /** 封存（不刪除） */
  archiveClass: (classId: number) => post<SchoolClass>(`/classes/${classId}/archive`),
  unarchiveClass: (classId: number) => post<SchoolClass>(`/classes/${classId}/unarchive`),
  /** 從備課庫加入單元（已取用則不重複） */
  assignUnit: (classId: number, unitId: number, note?: string) =>
    post<ClassDetail>(`/classes/${classId}/units`, { unit_id: unitId, ...(note !== undefined ? { note } : {}) }),
  updateClassUnit: (classId: number, unitId: number, note: string) =>
    put<ClassDetail>(`/classes/${classId}/units/${unitId}`, { note }),
  /** 從這個班級移除（單元留在備課庫，課堂紀錄保留） */
  unassignUnit: (classId: number, unitId: number) => del<ClassDetail>(`/classes/${classId}/units/${unitId}`),
  reorderClassUnits: (classId: number, unitIds: number[]) =>
    put<ClassDetail>(`/classes/${classId}/units/order`, { unit_ids: unitIds }),
  coreQuestions: () => get<CoreQuestion[]>("/core/questions"),
  getCore: (unitId: number) => get<CoreVersion>(`/units/${unitId}/core`),
  saveCoreDraft: (unitId: number, body: CoreDraftRequest) =>
    put<CoreVersion>(`/units/${unitId}/core/draft`, body),
  completeCore: (unitId: number) => post<CoreVersion>(`/units/${unitId}/core/complete`),
  coreAssist: (body: CoreAssistRequest) => post<AiResult<CoreAssistOutput>>("/core/assist", body),
  /** 「需要協助」第 2 層：同一種單元類型、其他單元的 CoRe 範例（#286）。 */
  coreExample: (unitId: number, questionId: QuestionId, focusId?: number) =>
    get<CoreExampleForUnit>(`/units/${unitId}/core/example`, {
      question_id: questionId,
      ...(focusId === undefined ? {} : { focus_id: focusId }),
    }),
  /** #286: offer 「Manna 有個問題想問你」 for a written cell (same answer → same follow-up). */
  offerFollowUp: (unitId: number, body: { focus_id: number; question_id: QuestionId }) =>
    post<CoreFollowUp>(`/units/${unitId}/core/follow-ups`, body),
  openFollowUp: (id: number, body: { ai_interaction_id: number | null }) =>
    post<CoreFollowUp>(`/core/follow-ups/${id}/open`, body),
  answerFollowUp: (id: number, answer: string) => put<CoreFollowUp>(`/core/follow-ups/${id}`, { answer }),
  dismissFollowUp: (id: number) => post<CoreFollowUp>(`/core/follow-ups/${id}/dismiss`),
  listLessons: (unitId: number) => get<UnitLesson[]>(`/units/${unitId}/lessons`),
  createLesson: (unitId: number, body: CreateLessonRequest) =>
    post<Lesson>(`/units/${unitId}/lessons`, body),
  /** 加入已做好的學習單：把我的備課裡做好的學習單放進單元，成為一節課例。 */
  addWorksheetToUnit: (unitId: number, worksheetId: number) =>
    post<UnitLesson>(`/units/${unitId}/worksheets`, { worksheet_id: worksheetId }),
  listStepwiseLessons: () => get<StepwiseLesson[]>("/stepwise-lessons"),
  getLesson: (lessonId: number, classId?: number | null) =>
    get<LessonDetail>(`/lessons/${lessonId}`, { class_id: classId || undefined }),
  updateLesson: (lessonId: number, body: UpdateLessonRequest, classId?: number | null) =>
    put<LessonDetail>(`/lessons/${lessonId}`, body, { class_id: classId || undefined }),
  lessonDeletePreview: (lessonId: number) => get<LessonDeletePreview>(`/lessons/${lessonId}/delete-preview`),
  /** 軟刪除：課例與連到它的學習單一起從畫面移除，研究紀錄保留 */
  deleteLesson: (lessonId: number) => del<LessonDeleted>(`/lessons/${lessonId}`),
  sendDecision: (interactionId: number, body: DecisionRequest) =>
    post<OkResponse>(`/ai/${interactionId}/decision`, body),
  scaffoldEvent: (body: ScaffoldEventRequest) => post<OkResponse>("/scaffold-events", body),
};
