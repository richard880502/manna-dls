import type {
  AdminCommunityCardPage,
  AdminCommunityPostPage,
  AdminCommunityReport,
  CommunityAvailability,
  CommunityComposeRequest,
  CommunityComposeResult,
  CommunityMine,
  CommunityMinePage,
  CommunityMineSummary,
  CommunityPage,
  CommunityPreview,
  CommunityQuery,
  CommunityReportRequest,
  CommunityReported,
  CommunitySettings,
  CommunityShareRequest,
  CommunityShareState,
  CommunityStickerState,
  MyCard,
  MyCardInput,
  PostImage,
  ProcessCandidate,
  ResourceDetail,
  ResourceMinePage,
  ResourcePage,
  ResourceQuery,
  ResourceRequest,
  TeacherCard,
  WorksheetResource,
  WorksheetResourcePage,
  WsExplanation,
  WsTemplateDetail,
} from "./types";
import { del, downloadBlob, formOf, get, post, put, request } from "./http";
import { blockPath } from "./worksheet";

export const communityApi = {
  communitySettings: () => get<CommunitySettings>("/admin/community-settings"),
  saveCommunitySettings: (change: { enabled?: boolean; resources_enabled?: boolean }) =>
    put<CommunitySettings>("/admin/community-settings", change),
  /** 主持人的社群貼文清單，新到舊；`hidden` 不給＝全部（分頁：`limit` 最多 60）。 */
  communityPosts: (q: { hidden?: boolean; reported?: boolean; limit?: number; offset?: number } = {}) =>
    get<AdminCommunityPostPage>("/admin/community/posts", q),
  hideCommunityPost: (postId: number, hidden: boolean) =>
    put<{ id: number; hidden: boolean }>(`/admin/community/posts/${postId}/hidden`, { hidden }),
  /** 一則貼文的回報（含回報者代號和說明），主持人專用 */
  communityReports: (postId: number) =>
    get<{ items: AdminCommunityReport[] }>(`/admin/community/posts/${postId}/reports`),
  /** 「不處理」：把這則貼文還沒處理的回報都結案 */
  dismissCommunityReports: (postId: number) =>
    put<{ id: number; dismissed: number }>(`/admin/community/posts/${postId}/reports`, { action: "dismiss" }),
  communityCards: (q: { hidden?: boolean; reported?: boolean; limit?: number; offset?: number } = {}) =>
    get<AdminCommunityCardPage>("/admin/community/cards", q),
  setCommunityCardHidden: (key: string, hidden: boolean) =>
    put<{ key: string; hidden: boolean }>(`/admin/community/cards/${encodeURIComponent(key)}/hidden`, { hidden }),
  dismissCommunityCardReports: (key: string) =>
    put<{ key: string; dismissed: number }>(`/admin/community/cards/${encodeURIComponent(key)}/reports`, {
      action: "dismiss",
    }),
  community: {
    explore: (q: CommunityQuery = {}) => get<CommunityPage>("/community/worksheets", q),
    /** 名片（#313）：一個名字的名片、它的學習單與資源、回報、我的名片 */
    /** `preview`: 個人設定's header reading her own card, which the server does not log as a visit (#339). */
    teacher: (key: string, opts: { preview?: boolean } = {}) =>
      get<TeacherCard>(`/community/teachers/${encodeURIComponent(key)}`, opts.preview ? { preview: true } : {}),
    teacherWorksheets: (key: string, q: CommunityQuery = {}) =>
      get<CommunityPage>(`/community/teachers/${encodeURIComponent(key)}/worksheets`, q),
    teacherResources: (key: string, q: ResourceQuery = {}) =>
      get<ResourcePage>(`/community/teachers/${encodeURIComponent(key)}/resources`, q),
    reportTeacher: (key: string, body: { note?: string }) =>
      post<CommunityReported>(`/community/teachers/${encodeURIComponent(key)}/report`, body),
    /** 名片主人的大頭貼圖檔（只有她上傳了圖、名片沒被主持人隱藏時） */
    teacherAvatar: (key: string) => downloadBlob(`/community/teachers/${encodeURIComponent(key)}/avatar`, "avatar.jpg"),
    myCard: () => get<MyCard>("/community/my-card"),
    setMyCard: (body: MyCardInput) => put<MyCard>("/community/my-card", body),
    saved: (q: CommunityQuery = {}) => get<CommunityPage>("/community/saves", q),
    mine: (q: CommunityQuery = {}) => get<CommunityMinePage>("/community/mine", q),
    mineSummary: () => get<CommunityMineSummary>("/community/mine/summary"),
    preview: (id: number, level?: string) => get<CommunityPreview>(`/community/worksheets/${id}`, { level }),
    save: (id: number) => post<{ id: number; saved: boolean }>(`/community/worksheets/${id}/save`),
    unsave: (id: number) => del<{ id: number; saved: boolean }>(`/community/worksheets/${id}/save`),
    remix: (id: number) => post<{ worksheet_id: number }>(`/community/worksheets/${id}/remix`),
    /** 送（或換）一張預設貼紙；一人一份學習單一張 */
    giveSticker: (id: number, sticker: string) =>
      put<CommunityStickerState>(`/community/worksheets/${id}/sticker`, { sticker }),
    takeBackSticker: (id: number) => del<CommunityStickerState>(`/community/worksheets/${id}/sticker`),
    useAsTemplate: (id: number) => post<WsTemplateDetail>(`/community/worksheets/${id}/template`),
    compose: (body: CommunityComposeRequest) => post<CommunityComposeResult>("/community/compose", body),
    composeAvailability: (worksheetIds: number[]) =>
      post<CommunityAvailability>("/community/compose/availability", { worksheet_ids: worksheetIds }),
    /** 一份自己的學習單的分享狀態（和「我的分享」的一列相同）：我的備課的「分享」用它打開分享視窗 */
    shareState: (worksheetId: number) => get<CommunityMine>(`/worksheets/${worksheetId}/share`),
    share: (worksheetId: number, body: CommunityShareRequest) =>
      put<CommunityShareState>(`/worksheets/${worksheetId}/share`, body),
    /** 分享時可以一起分享的教師歷程（自己的學習單） */
    process: (worksheetId: number) => get<{ items: ProcessCandidate[] }>(`/worksheets/${worksheetId}/share/process`),
    /** 原作者對副本裡一個大題的說明；讀取不算打開過 */
    explanation: (worksheetId: number, blockId: string) =>
      get<WsExplanation>(blockPath(worksheetId, blockId, "explanation")),
    /** 說明已經顯示在畫面上；伺服器只記第一次 */
    explanationOpened: (worksheetId: number, blockId: string) =>
      request<{ first_opened_at: string }>("POST", blockPath(worksheetId, blockId, "explanation/opened"), {
        json: {},
        keepalive: true,
      }),
    /** 預覽裡的一張圖（JPEG；帶老師的權杖） */
    picture: (id: number, imageId: number) =>
      downloadBlob(`/community/worksheets/${id}/images/${imageId}`, "picture.jpg"),
    /** 貼文的一張圖（任何一種貼文；帶老師的權杖） */
    postImage: (imageId: number) => downloadBlob(`/community/post-images/${imageId}`, "picture.jpg"),
    deletePostImage: (imageId: number) => del<{ id: number; deleted: boolean }>(`/community/post-images/${imageId}`),
    /** 回報一份分享的學習單或一則資源（作者不會知道） */
    reportWorksheet: (id: number, body: CommunityReportRequest) =>
      post<CommunityReported>(`/community/worksheets/${id}/report`, body),
    reportResource: (id: number, body: CommunityReportRequest) =>
      post<CommunityReported>(`/community/resources/${id}/report`, body),
    /** 分享學習單時附上的圖片；貼文還沒有時由伺服器先建一則「不公開」的 */
    addShareImage: (worksheetId: number, file: File) =>
      request<PostImage>("POST", `/worksheets/${worksheetId}/share/images`, { form: formOf({}, file) }),
    resources: {
      explore: (q: ResourceQuery = {}) => get<ResourcePage>("/community/resources", q),
      saved: (q: ResourceQuery = {}) => get<ResourcePage>("/community/resources/saves", q),
      mine: (q: { limit?: number; offset?: number } = {}) => get<ResourceMinePage>("/community/resources/mine", q),
      get: (id: number) => get<ResourceDetail>(`/community/resources/${id}`),
      create: (body: ResourceRequest) => post<ResourceDetail>("/community/resources", body),
      update: (id: number, body: ResourceRequest) => put<ResourceDetail>(`/community/resources/${id}`, body),
      remove: (id: number) => del<{ id: number; deleted: boolean }>(`/community/resources/${id}`),
      save: (id: number) => post<{ id: number; saved: boolean }>(`/community/resources/${id}/save`),
      unsave: (id: number) => del<{ id: number; saved: boolean }>(`/community/resources/${id}/save`),
      addImage: (id: number, file: File) =>
        request<PostImage>("POST", `/community/resources/${id}/images`, { form: formOf({}, file) }),
    },
  },
  /** 搭配資源：掛在自己的學習單上的教師端參考（docs/API.md「資源的關聯、搭配學習單」） */
  worksheetResources: {
    list: (worksheetId: number) => get<WorksheetResourcePage>(`/worksheets/${worksheetId}/resources`),
    add: (worksheetId: number, body: { post_id: number; block_id?: string | null }) =>
      post<WorksheetResource>(`/worksheets/${worksheetId}/resources`, body),
    remove: (worksheetId: number, postId: number) =>
      del<{ post_id: number; used: boolean }>(`/worksheets/${worksheetId}/resources/${postId}`),
  },
};
