import type { MaterialOcr } from "../api/types";
import { ocrPage } from "./ocr";

export const DRAFT_REVIEW_TITLE = "我已有初稿，請 Manna 檢核";

// A PDF draft is always read by OCR first, for its layout (docs/API.md「初稿檢核」). The upload
// form says so before the file goes, waits for the reading, and says when the file's own text
// is used instead (OCR off here, its run failed or read nothing, or the server's `draft_note`:
// too many pages, a file already in use): the server then cuts that text as before.
export const DRAFT_PDF_PRIVACY = "上傳的 PDF 會先用文字辨識服務讀取版面，再由 Manna 分成區塊。";
export const DRAFT_LAYOUT_WAIT = "讀好就可以按「儲存初稿並檢核」，不用重新上傳。";
export const DRAFT_OCR_FAILED = "也可以直接送出，Manna 會改用檔案裡的文字分區塊。";
export const DRAFT_OCR_OFF = "這次沒有用文字辨識，會直接用檔案裡的文字分區塊。";
export const DRAFT_OCR_EMPTY = "文字辨識沒有讀到文字，會直接用檔案裡的文字分區塊。";

/** 「Manna 正在讀初稿的版面（第 2／3 頁）…」: not a scan, so not the usual 「辨識掃描檔」. */
export function draftLayoutLine(p: Pick<MaterialOcr, "done_pages" | "total_pages">): string {
  return p.total_pages > 0
    ? `Manna 正在讀初稿的版面（第 ${ocrPage(p)}／${p.total_pages} 頁）…`
    : "Manna 正在讀初稿的版面…";
}
