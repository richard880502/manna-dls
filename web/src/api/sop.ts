import type {
  AiResult,
  SaveSopMaterialRequest,
  SavedSop,
  SopContent,
  SopEnglishSuggestion,
  SopJob,
  SopJobKind,
  SopObjectiveEnglishRequest,
  SopProceduralSteps,
  SopProceduralStepsRequest,
  SopRedoRequest,
  SopState,
  SopTextEnglishRequest,
} from "./types";
import { get, post, put } from "./http";

export const sopApi = {
  // 課例 SOP
  getSop: (lessonId: number) => get<SopState>(`/lessons/${lessonId}/sop`),
  /** 自動儲存：內容有變才會多一個版本 */
  saveSop: (lessonId: number, content: SopContent) => put<SavedSop>(`/lessons/${lessonId}/sop`, { content }),
  /** 教材由伺服器分段；段落 id 在文字不變時沿用 */
  saveSopMaterial: (lessonId: number, body: SaveSopMaterialRequest) =>
    put<SopState>(`/lessons/${lessonId}/sop/material`, body),
  /** 建立背景工作並立刻回來；之後用 getSopJob 輪詢 */
  startSopJob: (lessonId: number, kind: SopJobKind, classId?: number | null, redo?: SopRedoRequest) =>
    post<SopJob>(`/lessons/${lessonId}/sop/${kind === "exit_ticket" ? "exit-ticket" : kind}`, {
      class_id: classId || undefined,
      ...(redo ?? {}),
    }),
  /** 幫我修英文：一次短呼叫，直接回答 */
  sopObjectiveEnglish: (lessonId: number, body: SopObjectiveEnglishRequest) =>
    post<AiResult<SopEnglishSuggestion>>(`/lessons/${lessonId}/sop/objective-english`, body),
  /** 幫我修英文（第 5、6、7 步）：教師寫的題目、暖身活動、Exit ticket 題目；一次短呼叫 */
  sopTextEnglish: (lessonId: number, body: SopTextEnglishRequest) =>
    post<AiResult<SopEnglishSuggestion>>(`/lessons/${lessonId}/sop/text-english`, body),
  /** 產生程序鷹架：程式依任務產生，不用模型 */
  sopProceduralSteps: (
    lessonId: number,
    body: SopProceduralStepsRequest,
  ) => post<SopProceduralSteps>(`/lessons/${lessonId}/sop/procedural-steps`, body),
  getSopJob: (jobId: number) => get<SopJob>(`/sop-jobs/${jobId}`),
};
