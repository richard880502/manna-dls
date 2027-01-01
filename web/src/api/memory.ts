import type {
  MemoryIndexStatus,
  MemoryPreview,
  MemorySettings,
  MemoryState,
  MemorySuggestion,
  MemorySuggestionsQuery,
  OkResponse,
} from "./types";
import { del, get, post, put } from "./http";

export const memoryApi = {
  memories: () => get<MemoryState>("/me/memories"),
  previewMemory: (text: string) => post<MemoryPreview>("/me/memories/preview", { text }),
  confirmMemory: (candidate_id: number, keepBoth = false) =>
    post<{ id: number; unchanged?: boolean }>("/me/memories", keepBoth ? { candidate_id, confirmed: true, keep_both: true } : { candidate_id, confirmed: true }),
  /** 取消預覽：伺服器記錄老師拒絕這項整理結果，之後不能再確認。 */
  /** `edit`: 老師要修改後再記住（研究紀錄為「修改」而不是「不用」）。 */
  cancelMemory: (candidate_id: number, edit = false) => post<{ ok: boolean; cancelled: boolean }>("/me/memories", edit ? { candidate_id, confirmed: false, edit: true } : { candidate_id, confirmed: false }),
  memorySuggestions: (filter: MemorySuggestionsQuery) =>
    get<{ candidates: MemorySuggestion[] }>("/me/memories/candidates", {
      prep_session_id: filter.prep_session_id ? String(filter.prep_session_id) : undefined,
      worksheet_id: filter.worksheet_id ? String(filter.worksheet_id) : undefined,
    }),
  memorySuggestionShown: (id: number) => post<OkResponse>(`/me/memories/candidates/${id}/shown`, {}),
  removeMemory: (id: number) => del<OkResponse>(`/me/memories/${id}`),
  memorySettings: () => get<MemorySettings>("/admin/memory-settings"),
  saveMemorySettings: (enabled: boolean, wide_detection?: boolean) => put<MemorySettings>("/admin/memory-settings", { enabled, wide_detection }),
  set_class_memory: (value: boolean) => put<MemorySettings>("/admin/memory-settings", { enabled: true, class_memory: value }),
  set_class_memory_prep: (value: boolean) => put<MemorySettings>("/admin/memory-settings", { enabled: true, class_memory_prep: value }),
  memoryIndex: () => get<MemoryIndexStatus>("/admin/memory-index"),
  rebuildMemoryIndex: () => post<OkResponse>("/admin/memory-index/rebuild", {}),
};
