import type {
  FillVocabularyMeaningsRequest,
  WorksheetState,
  WsLevel,
  WsVocabApplied,
  WsVocabApplyRequest,
  WsVocabCheck,
  WsVocabSuggestions,
} from "./types";
import { get, post } from "./http";

export const worksheetVocabularyApi = {
  /** 補上中文字義／字詞表鷹架的詞性與字義：只有缺的才請 Manna 寫（一次呼叫），沒有缺的不呼叫 */
  fillVocabularyMeanings: (id: number, scope: FillVocabularyMeaningsRequest) =>
    post<WorksheetState & { notice: string | null; filled: number }>(`/worksheets/${id}/vocabulary-meanings`, scope),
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
};
