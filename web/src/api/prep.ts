import type {
  AskPlanPartRequest,
  CreatePrepSessionRequest,
  CreatePrepTurnRequest,
  ObjectiveDraftProgress,
  ObjectiveDraftRequest,
  ObjectiveDraftResult,
  OkResponse,
  OpenedPrepSession,
  PlanPartAnswer,
  PrepImage,
  PrepSession,
  PrepSessionList,
  PrepTurn,
  PrepTurnRating,
  SavePlanPartRequest,
  SavePrepRatingRequest,
  UpdatePrepSessionRequest,
  PatternRuleRequest,
  PatternRuleResult,
  PatternSuggestionRequest,
  PatternSuggestionResult,
  WordSuggestionRequest,
  WordSuggestionResult,
  ExampleResults,
  ExampleSentenceRequest,
} from "./types";
import { del, download, downloadBlob, formOf, get, post, put, request } from "./http";

export const prepApi = {
  // 備課對話（prep sessions）
  listPrepSessions: () => get<PrepSessionList>("/prep-sessions"),
  /** 201：第一個 turn 已開始 */
  createPrepSession: (body: CreatePrepSessionRequest) => post<PrepSession>("/prep-sessions", body),
  /** 兩個目標都沒寫時，產生前先請 Manna 草擬（SIOP G2、G3） */
  draftObjectives: (body: ObjectiveDraftRequest) => post<ObjectiveDraftResult>("/objective-drafts", body),
  /** 單字學習單：請 Manna 從文章挑要教的字 */
  suggestWords: (body: WordSuggestionRequest) => post<WordSuggestionResult>("/word-suggestions", body),
  /** 句型學習單：請 Manna 從文章挑句型 */
  suggestPatterns: (body: PatternSuggestionRequest) => post<PatternSuggestionResult>("/pattern-suggestions", body),
  /** 句型學習單：請 Manna 整理句型的規則 */
  patternRule: (body: PatternRuleRequest) => post<PatternRuleResult>("/pattern-rule", body),
  /** 單字／句型學習單：找例句（歷屆試題、日常短句、文章、文學；不用 AI） */
  searchExampleSentences: (body: ExampleSentenceRequest) => post<ExampleResults>("/example-sentences", body),
  /** 草擬目標進行中的步驟（用送出時的 progress_id） */
  objectiveDraftProgress: (key: string) =>
    get<ObjectiveDraftProgress>(`/objective-drafts/progress/${encodeURIComponent(key)}`),
  getPrepSession: (id: number) => get<PrepSession>(`/prep-sessions/${id}`),
  /** 用對話修改：這份學習單的備課對話；沒有就建立一個（201），有了就是那一個（200）。 */
  openWorksheetPrepSession: (worksheetId: number) =>
    post<OpenedPrepSession>(`/worksheets/${worksheetId}/prep-session`, {}),
  /** 只選要用的段落：`null` 或空陣列＝全部。教材本身不變 */
  putPrepMaterialSelection: (id: number, paragraphIds: string[] | null) =>
    put<PrepSession>(`/prep-sessions/${id}/material-selection`, { paragraph_ids: paragraphIds }),
  updatePrepSession: (id: number, body: UpdatePrepSessionRequest) =>
    request<PrepSession>("PATCH", `/prep-sessions/${id}`, { json: body }),
  /** 硬刪除對話；做出來的學習單保留 */
  deletePrepSession: (id: number) => del<OkResponse>(`/prep-sessions/${id}`),
  /** 202；另一個 turn 進行中 → 409 */
  createPrepTurn: (id: number, body: CreatePrepTurnRequest) =>
    post<PrepSession>(`/prep-sessions/${id}/turns`, body),
  /** 復原這一輪（chat）對學習單的修改；之後又改過會是 409（含中文說明）。回傳更新後的這一輪 */
  undoPrepTurn: (id: number, turnId: number) => post<PrepTurn>(`/prep-sessions/${id}/turns/${turnId}/undo`),
  /** 改課堂活動的一區（#351）；這一區之後被改過 → 409，值不合規則 → 400（中文說明）。回傳更新後的這一輪 */
  savePlanPart: (id: number, turnId: number, body: SavePlanPartRequest) => put<PrepTurn>(`/prep-sessions/${id}/turns/${turnId}/plan`, body),
  /** 問 Manna 這一部分要怎麼改（#351）；要求不合規則或呼叫失敗 → 400，這一輪還在跑 → 409 */
  askPlanPart: (id: number, turnId: number, body: AskPlanPartRequest) => post<PlanPartAnswer>(`/prep-sessions/${id}/turns/${turnId}/plan/ask`, body),
  /** 409 while the kit is still being made; 400 for a turn that is not a kit. */
  exportPrepKit: (id: number, turnId: number) =>
    download(`/prep-sessions/${id}/turns/${turnId}/kit`, { format: "docx" }, "教學套件.docx"),
  /**
   * A 課堂活動 turn as one DOCX (the same 教學流程 as a kit's). 409 while it runs or when it has no
   * plan; 400 for a turn that is not a 課堂活動.
   */
  exportPrepActivity: (id: number, turnId: number) =>
    download(`/prep-sessions/${id}/turns/${turnId}/activity`, { format: "docx" }, "課堂活動.docx"),
  /** 上傳一張要附在訊息上的圖（png、jpg、webp，≤5 MB）→ 201 */
  uploadPrepImage: (id: number, file: File) =>
    request<PrepImage>("POST", `/prep-sessions/${id}/images`, { form: formOf({}, file) }),
  /** 一張附上的圖（JPEG；帶老師的權杖） */
  prepImage: (id: number, imageId: number) =>
    downloadBlob(`/prep-sessions/${id}/images/${imageId}`, "image.jpg"),
  /** 拿掉還沒送出的圖 */
  deletePrepImage: (id: number, imageId: number) => del<OkResponse>(`/prep-sessions/${id}/images/${imageId}`),
  /** 滿意度調查 (#616)：問題第一次出現時呼叫一次；已經問過就什麼都不做（200） */
  showRating: (id: number, turnId: number) =>
    post<PrepTurnRating>(`/prep-sessions/${id}/turns/${turnId}/rating/shown`, {}),
  /** 存分數、原因與留言；略過之後再評分也算評過（200） */
  saveRating: (id: number, turnId: number, body: SavePrepRatingRequest) =>
    put<PrepTurnRating>(`/prep-sessions/${id}/turns/${turnId}/rating`, body),
  /** 這次不評（200） */
  skipRating: (id: number, turnId: number) =>
    post<PrepTurnRating>(`/prep-sessions/${id}/turns/${turnId}/rating/skip`, {}),
};
