import type { SopSyncPreview, SopSyncResult, WsExportPart, WsExportQuery, WsLevel } from "./types";
import { download, get, post } from "./http";

export const worksheetRequestsApi = {
  worksheetSopSyncPreview: (id: number) => get<SopSyncPreview>(`/worksheets/${id}/sop-sync`),
  /** 只有教師按了確認才呼叫 */
  applyWorksheetSopSync: (id: number, keys: string[], preview: Pick<SopSyncPreview, "sop_version_no" | "worksheet_version_no" | "worksheet_updated_at" | "lesson_id">) =>
    post<SopSyncResult>(`/worksheets/${id}/sop-sync`, { confirm: true, keys, sop_version_no: preview.sop_version_no, worksheet_version_no: preview.worksheet_version_no, worksheet_updated_at: preview.worksheet_updated_at, lesson_id: preview.lesson_id }),
  exportWorksheet: (id: number, query: WsExportQuery) =>
    download(`/worksheets/${id}/export`, { ...query }, `worksheet.${query.format}`),
  worksheetExportOptions: (id: number) => get<{ activity: boolean }>(`/worksheets/${id}/export-options`),
  exportWorksheetBundle: (id: number, level: WsLevel, parts: WsExportPart[], withText = false) =>
    download(
      `/worksheets/${id}/export-bundle`,
      { level, parts: parts.join(","), ...(withText ? { with_text: true } : {}) },
      `worksheet.${parts.length > 1 ? "zip" : parts[0]?.endsWith("-pdf") ? "pdf" : "docx"}`,
    ),
};
