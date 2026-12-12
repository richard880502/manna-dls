import type {
  Account,
  AdminLibraryList,
  AdminLibraryMaterial,
  AdminLibraryMaterialRow,
  AdminLibraryQuery,
  AdminLibraryTemplate,
  AdminLibraryTemplateRow,
  AdminLibraryUpdate,
  AdminLibraryUploadFields,
  AdminSettings,
  AdoptWsBlockVersionRequest,
  AiDailyLimit,
  AiModelRequest,
  AiModelSettings,
  AiTraffic,
  AskPlanPartRequest,
  ComposeAdaptation,
  CoreExample,
  CoreExampleImportResult,
  CoreExampleInput,
  CreateAnnotationRequest,
  CreateLibraryMaterialRequest,
  CreatePrepSessionRequest,
  CreatePrepTurnRequest,
  CreatePromptRequest,
  CreateWorksheetCommentRequest,
  CreateWorksheetRequest,
  CreateWorksheetSnapshotRequest,
  CreateWsTemplateRequest,
  CurriculumQuery,
  CurriculumSearchResult,
  EmbeddingStatus,
  FillVocabularyMeaningsRequest,
  ImportResult,
  KnowledgeImportResult,
  KnowledgeItemRow,
  KnowledgeItemsQuery,
  KnowledgeSummary,
  LessonRun,
  MaterialAnnotation,
  MaterialBrowse,
  MaterialBrowseQuery,
  MaterialDeleted,
  MaterialDetail,
  MaterialFileLink,
  MaterialLibrary,
  ObjectiveDraftProgress,
  ObjectiveDraftRequest,
  ObjectiveDraftResult,
  OkResponse,
  OpenedPrepSession,
  Page,
  PairResponse,
  Pairing,
  PlanPartAnswer,
  PrepImage,
  PrepSession,
  PrepSessionList,
  PrepTurn,
  PromptList,
  PromptVersion,
  RecordEvent,
  RecordOp,
  RemoteRun,
  RetireDemoResult,
  ReviewRequest,
  ReviseWorksheetBlockRequest,
  RevokePairingResponse,
  Role,
  RunDetail,
  SavePlanPartRequest,
  SaveWorksheetMaterialRequest,
  SaveWorksheetRequest,
  SavedPrompt,
  SiopCheck,
  SopSyncPreview,
  SopSyncResult,
  SyncResponse,
  TemplateBrowse,
  TemplateBrowseQuery,
  TryPromptRequest,
  TryResponse,
  UpdateAnnotationRequest,
  UpdateLibraryMaterialRequest,
  UpdatePrepSessionRequest,
  UpdateWorksheetCommentRequest,
  UpdateWsTemplateRequest,
  UploadLibraryMaterialRequest,
  UploadedMaterial,
  VocabularyItemsQuery,
  VocabularyRow,
  WorksheetComment,
  WorksheetImages,
  WorksheetPolishDecision,
  WorksheetPolishPreview,
  WorksheetPolishTarget,
  WorksheetState,
  WorksheetSummary,
  WsAudience,
  WsBlockAdopted,
  WsBlockHistory,
  WsExportPart,
  WsExportQuery,
  WsJobsState,
  WsLevel,
  WsProposal,
  WsProposalAccepted,
  WsSheet,
  WsSnapshot,
  WsTemplateDetail,
  WsTemplateList,
  WsVersionRestored,
  WsVersionRow,
  WsVocabApplied,
  WsVocabApplyRequest,
  WsVocabCheck,
  WsVocabSuggestions,
} from "./types";
import { del, download, downloadBlob, formOf, get, importCsv, post, put, request } from "./http";
import { authApi } from "./auth";
import { aboutMeApi } from "./aboutMe";
import { homeApi } from "./home";
import { notificationsApi } from "./notifications";
import { draftReviewsApi } from "./draftReviews";
import { memoryApi } from "./memory";
import { communityApi } from "./community";
import { preferencesApi } from "./preferences";
import { classesApi } from "./classes";
import { coreRevisionApi } from "./coreRevision";
import { sopApi } from "./sop";

export {
  ApiError,
  dispositionFilename,
  errorMessage,
  NETWORK_ERROR_MESSAGE,
  SESSION_EXPIRED_MESSAGE,
  setUnauthorizedHandler,
} from "./http";

const blockPath = (id: number, blockId: string, suffix: string) =>
  `/worksheets/${id}/blocks/${encodeURIComponent(blockId)}/${suffix}`;
const slotPath = (id: number, slotId: string) => `/worksheets/${id}/image-slots/${encodeURIComponent(slotId)}`;

export const api = {
  ...authApi,
  ...aboutMeApi,
  ...homeApi,
  ...notificationsApi,
  ...draftReviewsApi,
  ...memoryApi,
  ...communityApi,
  ...preferencesApi,
  ...classesApi,
  ...coreRevisionApi,
  ...sopApi,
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
  worksheetJobs: (id: number) => get<WsJobsState>(`/worksheets/${id}/jobs`),
  regenerateWorksheetBlock: (id: number, blockId: string) =>
    post<WorksheetState>(blockPath(id, blockId, "regenerate")),
  /** 「把素材交給 Manna」：這一區依老師的素材重寫 */
  supplyBlockMaterial: (id: number, blockId: string, body: import("./types").SuppliedMaterialBody) =>
    post<WorksheetState>(blockPath(id, blockId, "supplied-material"), body),
  restoreWordTable: (id: number, blockId: string) =>
    post<WorksheetState>(blockPath(id, blockId, "restore-word-table")),
  /** 補上中文字義／字詞表鷹架的詞性與字義：只有缺的才請 Manna 寫（一次呼叫），沒有缺的不呼叫 */
  fillVocabularyMeanings: (id: number, scope: FillVocabularyMeaningsRequest) =>
    post<WorksheetState & { notice: string | null; filled: number }>(`/worksheets/${id}/vocabulary-meanings`, scope),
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
  // 修改歷程
  worksheetBlockHistory: (id: number, blockId: string) =>
    get<WsBlockHistory>(blockPath(id, blockId, "history")),
  adoptWorksheetBlockVersion: (id: number, blockId: string, body: AdoptWsBlockVersionRequest) =>
    post<WsBlockAdopted>(blockPath(id, blockId, "adopt"), body),
  polishWorksheetText: (id: number, target: WorksheetPolishTarget, original: string) =>
    post<WorksheetPolishPreview>(`/worksheets/${id}/text-polish`, { target, original }),
  decideWorksheetPolish: (id: number, proposalId: number, body: WorksheetPolishDecision) =>
    post<{ version_no: number | null }>(`/worksheets/${id}/text-polish/${proposalId}/decision`, body),
  // 逐區修改與註記
  listWorksheetComments: (id: number) => get<WorksheetComment[]>(`/worksheets/${id}/comments`),
  createWorksheetComment: (id: number, body: CreateWorksheetCommentRequest) =>
    post<WorksheetComment>(`/worksheets/${id}/comments`, body),
  updateWorksheetComment: (id: number, commentId: number, body: UpdateWorksheetCommentRequest) =>
    request<WorksheetComment>("PATCH", `/worksheets/${id}/comments/${commentId}`, { json: body }),
  deleteWorksheetComment: (id: number, commentId: number) =>
    del<{ deleted: boolean }>(`/worksheets/${id}/comments/${commentId}`),
  /** 202：在背景改這一區（status running），之後輪詢 listWorksheetProposals */
  reviseWorksheetBlock: (id: number, blockId: string, body: ReviseWorksheetBlockRequest) =>
    post<WsProposal>(blockPath(id, blockId, "revise"), body),
  /** 每一區還在等教師決定的那一個（running、proposed、failed、stale） */
  listWorksheetProposals: (id: number) => get<WsProposal[]>(`/worksheets/${id}/proposals`),
  /** 採用：寫成新版本；區塊之後被改過 → 409 */
  acceptWorksheetProposal: (id: number, proposalId: number) =>
    post<WsProposalAccepted>(`/worksheets/${id}/proposals/${proposalId}/accept`),
  /** 放棄（failed／stale 時是「知道了」） */
  rejectWorksheetProposal: (id: number, proposalId: number) =>
    post<WsProposal>(`/worksheets/${id}/proposals/${proposalId}/reject`),
  // 請 Manna 配合新課文調整
  composeAdaptation: (id: number) => get<ComposeAdaptation | null>(`/worksheets/${id}/compose-adaptation`),
  cancelComposeAdaptation: (id: number) =>
    post<{ cancelled: boolean }>(`/worksheets/${id}/compose-adaptation/cancel`),
  worksheetSopSyncPreview: (id: number) => get<SopSyncPreview>(`/worksheets/${id}/sop-sync`),
  /** 只有教師按了確認才呼叫 */
  applyWorksheetSopSync: (id: number, keys: string[], preview: Pick<SopSyncPreview, "sop_version_no" | "worksheet_version_no" | "worksheet_updated_at" | "lesson_id">) =>
    post<SopSyncResult>(`/worksheets/${id}/sop-sync`, { confirm: true, keys, sop_version_no: preview.sop_version_no, worksheet_version_no: preview.worksheet_version_no, worksheet_updated_at: preview.worksheet_updated_at, lesson_id: preview.lesson_id }),
  linkWorksheet: (id: number, lessonId: number | null) =>
    put<WorksheetState>(`/worksheets/${id}/link`, { lesson_id: lessonId }),
  saveWorksheetAsLesson: (id: number, unitId: number, title: string) =>
    post<WorksheetState>(`/worksheets/${id}/save-as-lesson`, { unit_id: unitId, title }),
  checkWorksheetVocabulary: (id: number, level: WsLevel, targetLevel?: number) =>
    post<WsVocabCheck>(`/worksheets/${id}/checks/vocabulary`, {
      level,
      ...(targetLevel !== undefined ? { target_level: targetLevel } : {}),
    }),
  worksheetChecks: (id: number) => get<WsVocabCheck[]>(`/worksheets/${id}/checks`),
  /** 超出級別的字：一次呼叫寫出所選字的字義（gloss）或換字（replace）建議；最多 20 個字 */
  suggestWorksheetVocab: (id: number, checkId: number, action: "gloss" | "replace", words: string[]) =>
    post<WsVocabSuggestions>(`/worksheets/${id}/checks/${checkId}/suggest`, { action, words }),
  /** 套用老師的選擇：寫成新版本並重新分析；分析之後學習單改過 → 409 */
  applyWorksheetVocab: (id: number, checkId: number, body: WsVocabApplyRequest) =>
    post<WsVocabApplied>(`/worksheets/${id}/checks/${checkId}/apply`, body),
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
  worksheetVersions: (id: number) => get<WsVersionRow[]>(`/worksheets/${id}/versions`),
  /** 某一版的學習單（唯讀預覽用；圖片是當時的圖） */
  worksheetVersionSheet: (id: number, versionNo: number, audience: WsAudience, level?: WsLevel) =>
    get<WsSheet>(`/worksheets/${id}/versions/${versionNo}/sheet`, { level, audience }),
  /** 為這一版命名：把最新一版標上名字（name 不給＝預設「版本 11/25 17:30」）；base_version_no 不是最新 → 409 */
  createWorksheetSnapshot: (id: number, body: CreateWorksheetSnapshotRequest) =>
    post<WsSnapshot>(`/worksheets/${id}/snapshots`, body),
  renameWorksheetSnapshot: (id: number, snapshotId: number, name: string) =>
    request<WsSnapshot>("PATCH", `/worksheets/${id}/snapshots/${snapshotId}`, { json: { name } }),
  /** 只拿掉名稱，版本不刪 */
  removeWorksheetSnapshot: (id: number, snapshotId: number) =>
    del<OkResponse>(`/worksheets/${id}/snapshots/${snapshotId}`),
  /** 還原成這一版（寫成新的一版）；base_version_no＝畫面上看到的最新版，不是的話 409 */
  restoreWorksheetVersion: (id: number, versionNo: number, baseVersionNo: number) =>
    post<WsVersionRestored>(`/worksheets/${id}/versions/${versionNo}/restore`, {
      base_version_no: baseVersionNo,
    }),
  exportWorksheet: (id: number, query: WsExportQuery) =>
    download(`/worksheets/${id}/export`, { ...query }, `worksheet.${query.format}`),
  worksheetExportOptions: (id: number) => get<{ activity: boolean }>(`/worksheets/${id}/export-options`),
  exportWorksheetBundle: (id: number, level: WsLevel, parts: WsExportPart[]) =>
    download(
      `/worksheets/${id}/export-bundle`,
      { level, parts: parts.join(",") },
      `worksheet.${parts.length > 1 ? "zip" : parts[0]?.endsWith("-pdf") ? "pdf" : "docx"}`,
    ),
  /** 設定或拿掉版型；伺服器依版型重設 settings（拿掉時 settings 不動） */
  setWorksheetTemplate: (id: number, templateId: number | null) =>
    put<WorksheetState>(`/worksheets/${id}`, { template_id: templateId }),
  // 備課對話（prep sessions）
  listPrepSessions: () => get<PrepSessionList>("/prep-sessions"),
  /** 201：第一個 turn 已開始 */
  createPrepSession: (body: CreatePrepSessionRequest) => post<PrepSession>("/prep-sessions", body),
  /** 兩個目標都沒寫時，產生前先請 Manna 草擬（SIOP G2、G3） */
  draftObjectives: (body: ObjectiveDraftRequest) => post<ObjectiveDraftResult>("/objective-drafts", body),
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
  /** 這一輪最新的 SIOP 自我檢核（檢核中時輪詢）；還沒有 → 404 */
  getSiopCheck: (id: number, turnId: number) => get<SiopCheck>(`/prep-sessions/${id}/turns/${turnId}/siop-check`),
  /** 202：再檢核一次；這一輪沒有完成或檢核還在跑 → 409 */
  rerunSiopCheck: (id: number, turnId: number) =>
    post<SiopCheck>(`/prep-sessions/${id}/turns/${turnId}/siop-check`, {}),
  listWorksheetTemplates: () => get<WsTemplateList>("/worksheet-templates"),
  /** 202：在背景讀這份學習單的設計（status=extracting），之後輪詢 */
  createWorksheetTemplate: (body: CreateWsTemplateRequest) => post<WsTemplateDetail>("/worksheet-templates", body),
  getWorksheetTemplate: (id: number) => get<WsTemplateDetail>(`/worksheet-templates/${id}`),
  /** 有 content 就存成新的一版；讀取中 409 */
  updateWorksheetTemplate: (id: number, body: UpdateWsTemplateRequest) =>
    put<WsTemplateDetail>(`/worksheet-templates/${id}`, body),
  /** 只有 failed 可以重來 */
  retryWorksheetTemplate: (id: number) => post<WsTemplateDetail>(`/worksheet-templates/${id}/retry`),
  /** 永久刪除版型與所有版本；deletes_source_material 時原本上傳的檔案一起永久刪除（儲存空間失敗 → 503，什麼都沒刪） */
  deleteWorksheetTemplate: (id: number) => del<OkResponse>(`/worksheet-templates/${id}`),
  /** 平台範本另存成我的範本（scope personal、標題加「（我的版本）」），回傳新的那一份 */
  copyWorksheetTemplate: (id: number) => post<WsTemplateDetail>(`/worksheet-templates/${id}/copy`),
  // ---- 教材參考、我的教材、學習單範本（Phase 2.9 瀏覽）
  /** area=reference：知識庫的教材；area=mine：我的教材。分面只依 area 與 q 計算 */
  browseMaterials: (query: MaterialBrowseQuery) => get<MaterialBrowse>("/browse/materials", query),
  /** area=platform：平台範本（ready）；area=mine：我的範本（任何狀態） */
  browseTemplates: (query: TemplateBrowseQuery) => get<TemplateBrowse>("/browse/templates", query),
  // ---- 教材庫與註記（Phase 2.2）
  /** 自己的教材、用量與上傳限制；帶 lessonId 時只列連到那個課例的教材 */
  listLibraryMaterials: (lessonId?: number) =>
    get<MaterialLibrary>("/materials", { lesson_id: lessonId || undefined }),
  /** 我的範本：沒有範本在用的原檔（範本刪除了，或沒有做成範本），新到舊；刪除用 deleteLibraryMaterial */
  listOrphanedSamples: () =>
    get<MaterialLibrary>("/materials", { purpose: "worksheet_sample", orphaned: "true" }).then((l) => l.materials),
  getLibraryMaterial: (id: number) => get<MaterialDetail>(`/materials/${id}`),
  /** 貼上的文字會被切成幾段（和存進教材庫時同一套規則；不存、不記錄） */
  splitPreview: (text: string) => post<{ paragraph_count: number }>("/materials/split-preview", { text }),
  /** 貼上文字或加入網址 */
  createLibraryMaterial: (body: CreateLibraryMaterialRequest) => post<MaterialDetail>("/materials", body),
  /** 上傳檔案（multipart）；後端檢查副檔名、內容、大小與用量 */
  uploadLibraryMaterial: (
    file: File,
    fields: UploadLibraryMaterialRequest = {},
  ) => {
    const { title, source_note, lesson_id, purpose, read_layout } = fields;
    return request<UploadedMaterial>("POST", "/materials/upload", {
      form: formOf({ title, source_note, lesson_id, purpose, read_layout: read_layout ? "true" : undefined }, file),
    });
  },
  updateLibraryMaterial: (id: number, body: UpdateLibraryMaterialRequest) =>
    put<MaterialDetail>(`/materials/${id}`, body),
  /** 永久刪除：原檔、擷取文字、段落與註記一併刪除 */
  deleteLibraryMaterial: (id: number) => del<MaterialDeleted>(`/materials/${id}`),
  /**
   * 用 OCR 重新讀取（Phase 2.10）：202 回來時 ocr.status = "queued"。辨識中 → 409；不是上傳的 PDF
   * 或圖片 → 400；這個環境沒有開啟 OCR → 503。自己的教材，或管理員的平台教材
   */
  runMaterialOcr: (id: number) => post<MaterialDetail>(`/materials/${id}/ocr`),
  /** 給 img／audio／video 用的短時效連結（指向本站 API，不是儲存空間） */
  materialFileLink: (id: number) => post<MaterialFileLink>(`/materials/${id}/file-link`),
  /** One page of an uploaded PDF as a picture (JPEG), for looking at the original file; `signal` stops it. */
  materialPage: (id: number, page: number, signal?: AbortSignal) =>
    downloadBlob(`/materials/${id}/pages/${page}`, "page.jpg", signal),
  /** 知識庫的預覽圖：上傳的 PDF 第 1 頁或圖片，480 px 寬的 JPEG；其他教材 404 */
  materialThumbnail: (id: number) => downloadBlob(`/materials/${id}/thumbnail`, "thumbnail.jpg"),
  /** 我的作品卡片的預覽圖：學生版第 1 頁，480 px 寬的 JPEG；還在產生（409）或做不出圖時錯誤 */
  worksheetThumbnail: (id: number) => downloadBlob(`/worksheets/${id}/thumbnail`, "thumbnail.jpg"),
  listAnnotations: (materialId: number) => get<MaterialAnnotation[]>(`/materials/${materialId}/annotations`),
  createAnnotation: (materialId: number, body: CreateAnnotationRequest) =>
    post<MaterialAnnotation>(`/materials/${materialId}/annotations`, body),
  updateAnnotation: (id: number, body: UpdateAnnotationRequest) => put<MaterialAnnotation>(`/annotations/${id}`, body),
  deleteAnnotation: (id: number) => del<{ deleted: boolean }>(`/annotations/${id}`),
  // Teach & Record
  listRuns: (classId?: number | null) => get<LessonRun[]>("/runs", { class_id: classId || undefined }),
  listLessonRuns: (lessonId: number) => get<LessonRun[]>(`/lessons/${lessonId}/runs`),
  /** 開始本節課（同一班已有進行中的課 → 409；單元有多個班級而沒帶班級 → 409） */
  startRun: (lessonId: number, classId?: number | null) =>
    post<LessonRun>(`/lessons/${lessonId}/runs`, { class_id: classId || undefined }),
  getRun: (runId: number) => get<RunDetail>(`/runs/${runId}`),
  /** 結束本節課並回顧 */
  endRun: (runId: number) => post<LessonRun>(`/runs/${runId}/end`),
  syncRunEvents: (runId: number, ops: RecordOp[]) => post<SyncResponse>(`/runs/${runId}/events/sync`, { ops }),
  reviewEvent: (runId: number, deviceEventId: string, body: ReviewRequest) =>
    put<RecordEvent>(`/runs/${runId}/events/${encodeURIComponent(deviceEventId)}/review`, body),
  completeReview: (runId: number) => post<LessonRun>(`/runs/${runId}/review/complete`),
  createPairing: (runId: number) => post<Pairing>(`/runs/${runId}/pairing`),
  /** 撤銷未使用的配對碼與已配對的遙控器 */
  revokePairing: (runId: number) => del<RevokePairingResponse>(`/runs/${runId}/pairing`),
  // 知識庫與詞彙（Phase 2.0）：教師查詢
  /** 課綱條目：依關鍵字排序；沒有關鍵字時依代碼列出。預設高中、英語相關科目。 */
  searchCurriculum: (query: CurriculumQuery = {}) =>
    get<CurriculumSearchResult>("/knowledge/curriculum", query),
  // 知識庫管理（主持人或知識庫管理員）
  knowledge: {
    summary: () => get<KnowledgeSummary>("/admin/knowledge/summary"),
    importItems: (csv: string, dryRun: boolean) => importCsv<KnowledgeImportResult>("/admin/knowledge/import", csv, dryRun),
    importVocabulary: (csv: string, dryRun: boolean) => importCsv<KnowledgeImportResult>("/admin/vocabulary/import", csv, dryRun),
    /** 語意索引的涵蓋率與最近一次建立 */
    embeddings: () => get<EmbeddingStatus>("/admin/knowledge/embeddings"),
    /** 在背景建立語意索引（只補缺少或過期的；force 全部重做），回 202 */
    rebuildEmbeddings: (force = false) =>
      post<EmbeddingStatus>("/admin/knowledge/embeddings/rebuild", { force }),
    retireDemo: (dryRun: boolean) =>
      request<RetireDemoResult>("POST", "/admin/knowledge/retire-demo", { query: { dry_run: String(dryRun) } }),
    items: (query: KnowledgeItemsQuery = {}) =>
      get<Page<KnowledgeItemRow>>("/admin/knowledge/items", query),
    vocabulary: (query: VocabularyItemsQuery = {}) =>
      get<Page<VocabularyRow>>("/admin/vocabulary/items", query),
  },
  // 主持人
  admin: {
    getSettings: () => get<AdminSettings>("/admin/settings"),
    /** Only the switches in `body` change; the answer has all of them. */
    updateSettings: (body: Partial<AdminSettings>) => put<AdminSettings>("/admin/settings", body),
    /** 文字模型：目前設定、來源、可選項目 */
    getAiModel: () => get<AiModelSettings>("/admin/ai-model"),
    /** AI 請求：佇列現況、近一小時、近七天（只有彙總，沒有老師內容） */
    getAiTraffic: () => get<AiTraffic>("/admin/ai-traffic"),
    /** 每日 AI 用量上限（教師帳號；0 = 不限制） */
    getAiDailyLimit: () => get<AiDailyLimit>("/admin/ai-daily-limit"),
    saveAiDailyLimit: (limit: number) => put<AiDailyLimit>("/admin/ai-daily-limit", { limit }),
    /** 先用新設定試呼叫一次，成功才儲存並立刻生效；失敗回 400，什麼都不存 */
    saveAiModel: (body: AiModelRequest) => put<AiModelSettings>("/admin/ai-model", body),
    /** 刪除後台設定，回到環境變數預設 */
    resetAiModel: () => del<AiModelSettings>("/admin/ai-model"),
    /** 帳號與角色：未刪除的帳號，最早加入的在前 */
    listAccounts: () => get<Account[]>("/admin/accounts"),
    /** 變更角色；對方下一次操作時生效。自己的角色、最後一位主持人 → 409 */
    updateAccountRole: (id: number, role: Role) =>
      request<Account>("PATCH", `/admin/accounts/${id}`, { json: { role } }),
    /** 指定 Google Email：這個 Email 的 Google 帳戶第一次登入就綁到這個帳號 */
    assignGoogleEmail: (id: number, email: string) =>
      put<Account>(`/admin/accounts/${id}/google-email`, { email }),
    /** 解除 Google 綁定（也撤銷對方所有登入）；不能對自己 */
    unbindGoogle: (id: number) => del<Account>(`/admin/accounts/${id}/google`),
    /** 停用（立刻登出、不能再登入，內容保留）或恢復；不能停用自己 */
    setAccountDisabled: (id: number, disabled: boolean) =>
      put<Account>(`/admin/accounts/${id}/disabled`, { disabled }),
    listPrompts: () => get<PromptList>("/admin/prompts"),
    /** 一個 key 的所有版本，新的在前 */
    promptVersions: (key: string) => get<PromptVersion[]>(`/admin/prompts/${encodeURIComponent(key)}/versions`),
    /** 試產生：用還沒儲存的草稿跑一次，不存版本、不給老師看 */
    tryPrompt: (key: string, body: TryPromptRequest) =>
      post<TryResponse>(`/admin/prompts/${encodeURIComponent(key)}/try`, body),
    createPrompt: (body: CreatePromptRequest) => post<SavedPrompt>("/admin/prompts", body),
    importTeacherCases: (csv: string) =>
      importCsv<ImportResult>("/admin/teacher-cases/import", csv),
    /** CoRe 範例庫（#286）：研究團隊為其他單元寫的範例。 */
    coreExamples: () => get<CoreExample[]>("/admin/core-examples"),
    createCoreExample: (body: CoreExampleInput) => post<CoreExample>("/admin/core-examples", body),
    /** 修改：帶 version 時伺服器檢查版本，不同就回 409。 */
    updateCoreExample: (code: string, body: CoreExampleInput, version?: number) => {
      const path = `/admin/core-examples/${encodeURIComponent(code)}`;
      return put<CoreExample>(version === undefined ? path : `${path}?version=${version}`, body);
    },
    /** 停用：老師不再看到這則範例，舊版本保留。 */
    retireCoreExample: (code: string) => del<{ ok: true }>(`/admin/core-examples/${encodeURIComponent(code)}`),
    importCoreExamples: (csv: string, dryRun: boolean) =>
      importCsv<CoreExampleImportResult>("/admin/core-examples/import", csv, dryRun),
  },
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
