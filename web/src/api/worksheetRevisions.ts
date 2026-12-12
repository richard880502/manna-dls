import type {
  AdoptWsBlockVersionRequest,
  ComposeAdaptation,
  CreateWorksheetCommentRequest,
  ReviseWorksheetBlockRequest,
  UpdateWorksheetCommentRequest,
  WorksheetComment,
  WsBlockAdopted,
  WsBlockHistory,
  WsProposal,
  WsProposalAccepted,
} from "./types";
import { del, get, post, request } from "./http";
import { blockPath } from "./worksheet";

export const worksheetRevisionsApi = {
  // 修改歷程
  worksheetBlockHistory: (id: number, blockId: string) =>
    get<WsBlockHistory>(blockPath(id, blockId, "history")),
  adoptWorksheetBlockVersion: (id: number, blockId: string, body: AdoptWsBlockVersionRequest) =>
    post<WsBlockAdopted>(blockPath(id, blockId, "adopt"), body),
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
};
