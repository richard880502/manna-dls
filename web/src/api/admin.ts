import type {
  Account,
  AdminAnnouncement,
  AdminResearchStatements,
  AdminSettings,
  AiDailyLimit,
  AiModelRequest,
  AiModelSettings,
  AiTraffic,
  AnnouncementInput,
  ResearchStatement,
  BlindModelTest,
  BlindRound,
  BlindTestStatus,
  CoreExample,
  CoreExampleImportResult,
  CoreExampleInput,
  CreatePromptRequest,
  ImportResult,
  PromptList,
  PromptVersion,
  Role,
  SavedPrompt,
  StartBlindRound,
  TryPromptRequest,
  TryResponse,
} from "./types";
import { del, get, importCsv, post, put, request } from "./http";

export const adminApi = {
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
    /** 模型盲測 (#615)：進行中的那一輪、建議名單與可填的範圍 */
    getBlindTest: () => get<BlindTestStatus>("/admin/blind-test"),
    /** 先用這個模型試呼叫一次（不改目前的模型）；沒有通過也回 200，看 ok */
    testBlindModel: (body: AiModelRequest) => post<BlindModelTest>("/admin/blind-test/tests", body),
    /** 開始一輪盲測：名單固定，之後只能停用模型或結束這一輪 */
    startBlindRound: (body: StartBlindRound) => post<{ round: BlindRound }>("/admin/blind-test/rounds", body),
    /** 停用一個模型：它的對話改用平台預設模型，並標記為不列入比較 */
    stopBlindModel: (roundId: number, modelId: number) =>
      post<{ round: BlindRound }>(`/admin/blind-test/rounds/${roundId}/models/${modelId}/stop`, {}),
    /** 結束這一輪：所有對話的新輪次改用平台預設模型 */
    endBlindRound: (roundId: number) => post<{ round: BlindRound }>(`/admin/blind-test/rounds/${roundId}/end`, {}),
    /** 更新公告：全部，新的在前 */
    listAnnouncements: () => get<{ items: AdminAnnouncement[] }>("/admin/announcements"),
    createAnnouncement: (body: AnnouncementInput & { publish: boolean }) =>
      post<AdminAnnouncement>("/admin/announcements", body),
    updateAnnouncement: (id: number, body: Partial<AnnouncementInput>) =>
      request<AdminAnnouncement>("PATCH", `/admin/announcements/${id}`, { json: body }),
    /** 發布草稿，或把收回的重新顯示（不會再通知一次） */
    publishAnnouncement: (id: number) => post<AdminAnnouncement>(`/admin/announcements/${id}/publish`, {}),
    withdrawAnnouncement: (id: number) => post<AdminAnnouncement>(`/admin/announcements/${id}/withdraw`, {}),
    /** 只能刪草稿 */
    deleteAnnouncement: (id: number) => del<{ ok: true }>(`/admin/announcements/${id}`),
    /** 研究說明：每一版，新的在前，和目前各帳號的回答 */
    researchStatements: () => get<AdminResearchStatements>("/admin/research-statements"),
    /** 發布新的一版；和目前這一版相同 → 409 */
    publishResearchStatement: (body: string) => post<ResearchStatement>("/admin/research-statements", { body }),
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
