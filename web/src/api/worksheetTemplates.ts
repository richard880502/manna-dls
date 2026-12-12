import type { CreateWsTemplateRequest, OkResponse, UpdateWsTemplateRequest, WsTemplateDetail, WsTemplateList } from "./types";
import { del, get, post, put } from "./http";

export const worksheetTemplatesApi = {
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
};
