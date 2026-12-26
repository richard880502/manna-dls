import type {
  CreateWorksheetRequest,
  OkResponse,
  SaveWorksheetMaterialRequest,
  SaveWorksheetRequest,
  WorksheetImages,
  WorksheetPolishDecision,
  WorksheetPolishPreview,
  WorksheetPolishTarget,
  WorksheetState,
  WorksheetSummary,
  WsAudience,
  WsJobsState,
  WsLevel,
  WsSheet,
} from "./types";
import { del, downloadBlob, formOf, get, post, put, request } from "./http";

export const blockPath = (id: number, blockId: string, suffix: string) =>
  `/worksheets/${id}/blocks/${encodeURIComponent(blockId)}/${suffix}`;
export const slotPath = (id: number, slotId: string) => `/worksheets/${id}/image-slots/${encodeURIComponent(slotId)}`;

export const worksheetApi = {
  // 學習單產生器（Phase 2.3）
  listWorksheets: (lessonId?: number) =>
    get<WorksheetSummary[]>("/worksheets", { lesson_id: lessonId || undefined }),
  /** 有 lesson_id：從課例帶入；沒有：直接使用 */
  createWorksheet: (body: CreateWorksheetRequest) => post<WorksheetState>("/worksheets", body),
  getWorksheet: (id: number) => get<WorksheetState>(`/worksheets/${id}`),
  /** 自動儲存：content 有變才多一個版本 */
  saveWorksheet: (id: number, body: SaveWorksheetRequest) => put<WorksheetState>(`/worksheets/${id}`, body),
  saveWorksheetMaterial: (id: number, body: SaveWorksheetMaterialRequest) =>
    put<WorksheetState>(`/worksheets/${id}/material`, body),
  /** 只選要用的段落：`null` 或空陣列＝全部。教材庫那份不變 */
  putWorksheetMaterialSelection: (id: number, paragraphIds: string[] | null) =>
    put<WorksheetState>(`/worksheets/${id}/material-selection`, { paragraph_ids: paragraphIds }),
  /** 取消還在排隊的 AI 工作；已經開始或不存在 → 409 */
  cancelAiJob: (jobId: number) => del<void>(`/ai-jobs/${jobId}`),
  deleteWorksheet: (id: number) => del<OkResponse>(`/worksheets/${id}`),
  /** 建立背景工作並立刻回來；之後用 worksheetJobs 輪詢 */
  generateWorksheet: (id: number) => post<WorksheetState>(`/worksheets/${id}/generate`),
  /** 「差異化學習單」：以一般版為準做基礎版和進階版（背景工作，同 generate） */
  differentiateWorksheet: (id: number) => post<WorksheetState>(`/worksheets/${id}/differentiate`),
  worksheetJobs: (id: number) => get<WsJobsState>(`/worksheets/${id}/jobs`),
  regenerateWorksheetBlock: (id: number, blockId: string) =>
    post<WorksheetState>(blockPath(id, blockId, "regenerate")),
  /** 做好的單字學習單再加選活動：只做這幾個，放到固定的位置（背景工作，同 regenerate） */
  addWordExtras: (id: number, extras: import("./types").WsWordExtra[]) =>
    post<WorksheetState>(`/worksheets/${id}/word-extras`, { extras }),
  /** 「把素材交給 Manna」：這一區依老師的素材重寫 */
  supplyBlockMaterial: (id: number, blockId: string, body: import("./types").SuppliedMaterialBody) =>
    post<WorksheetState>(blockPath(id, blockId, "supplied-material"), body),
  restoreWordTable: (id: number, blockId: string) =>
    post<WorksheetState>(blockPath(id, blockId, "restore-word-table")),
  undoWorksheetBlock: (id: number, blockId: string) =>
    post<WorksheetState>(blockPath(id, blockId, "undo")),
  /** 加一張圖 → 請 Manna 畫：這一區最後加一個圖片位置，背景產圖 → 202 */
  addWorksheetPicture: (id: number, blockId: string, body: { description: string; caption?: string }) =>
    post<WorksheetState>(blockPath(id, blockId, "pictures"), body),
  /** 加一張圖 → 上傳我的圖（png、jpg、webp、gif；圖說可不填） */
  uploadWorksheetPicture: (id: number, blockId: string, file: File, caption?: string) =>
    request<WorksheetState>("POST", blockPath(id, blockId, "pictures/upload"), {
      form: formOf(caption ? { caption } : {}, file),
    }),
  suggestWorksheetChoices: (id: number, blockId: string, itemId: string, prompt: string) =>
    post<{ options: string[]; answer: string }>(`/worksheets/${id}/choice-suggestions`, {
      block_id: blockId, item_id: itemId, prompt,
    }),
  polishWorksheetText: (id: number, target: WorksheetPolishTarget, original: string) =>
    post<WorksheetPolishPreview>(`/worksheets/${id}/text-polish`, { target, original }),
  decideWorksheetPolish: (id: number, proposalId: number, body: WorksheetPolishDecision) =>
    post<{ version_no: number | null }>(`/worksheets/${id}/text-polish/${proposalId}/decision`, body),
  linkWorksheet: (id: number, lessonId: number | null) =>
    put<WorksheetState>(`/worksheets/${id}/link`, { lesson_id: lessonId }),
  saveWorksheetAsLesson: (id: number, unitId: number, title: string) =>
    post<WorksheetState>(`/worksheets/${id}/save-as-lesson`, { unit_id: unitId, title }),
  /** 學生版／教師版的投影（唯讀預覽用）；不給 level 時伺服器用第一個版本；base＝疊加式教師版的底稿版本 */
  worksheetSheet: (id: number, audience: WsAudience, level?: WsLevel, base?: WsLevel) =>
    get<WsSheet>(`/worksheets/${id}/sheet`, { level, audience, base }),
  /** 學習單的圖片：各圖片位置目前的圖 */
  worksheetImages: (id: number) => get<WorksheetImages>(`/worksheets/${id}/images`),
  /** 一張存好的圖（JPEG；帶老師的權杖） */
  worksheetImage: (id: number, imageId: number) =>
    downloadBlob(`/worksheets/${id}/images/${imageId}`, "picture.jpg"),
  /** 重畫（可附一句說明，≤200 字）→ 202 */
  regenerateWorksheetImage: (id: number, slotId: string, hint?: string) =>
    post<WorksheetImages>(
      `${slotPath(id, slotId)}/regenerate`,
      hint?.trim() ? { hint: hint.trim() } : {},
    ),
  /** 換成我的圖（png、jpg、webp、gif） */
  uploadWorksheetImage: (id: number, slotId: string, file: File) =>
    request<WorksheetImages>("POST", `${slotPath(id, slotId)}/upload`, { form: formOf({}, file) }),
  /** 拿掉這張圖 */
  removeWorksheetImage: (id: number, slotId: string) =>
    del<WorksheetImages>(slotPath(id, slotId)),
  /** 設定或拿掉版型；伺服器依版型重設 settings（拿掉時 settings 不動） */
  setWorksheetTemplate: (id: number, templateId: number | null) =>
    put<WorksheetState>(`/worksheets/${id}`, { template_id: templateId }),
};
