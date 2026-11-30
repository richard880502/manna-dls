import type { BrowseFileType, MaterialCard } from "../api/types";
import { ocrOpen } from "./ocr";

/** The badge in a card's corner. */
const FILE_TYPE_LABEL: Record<BrowseFileType, string> = {
  pdf: "PDF",
  docx: "Word",
  text: "文字",
  image: "圖片",
  audio: "音訊",
  video: "影片",
  link: "網址",
};

export const fileTypeLabel = (fileType: string): string =>
  Object.hasOwn(FILE_TYPE_LABEL, fileType) ? FILE_TYPE_LABEL[fileType as BrowseFileType] : fileType.toUpperCase();

/** 「約 2,900 字」: rounded, since it is a count of words read from a file. */
export function aboutWords(n: number): string {
  const rounded = n >= 1000 ? Math.round(n / 100) * 100 : n >= 100 ? Math.round(n / 10) * 10 : n;
  return `約 ${rounded.toLocaleString("en-US")} 字`;
}

export const NO_SELECTABLE_TEXT = "沒有可選取的文字";

/** The facts a card lists, one item each: 「PDF」「7 頁」「約 2,900 字」; 「貼上的文字」「6 段」; 「圖片」. */
export function materialCardMeta(c: Pick<MaterialCard, "kind" | "file_type" | "page_count" | "paragraph_count" | "word_count" | "text_status" | "ocr">): string[] {
  const hasText = c.text_status === "ready";
  if (c.kind === "text") return ["貼上的文字", hasText ? `${c.paragraph_count} 段` : ""].filter(Boolean);
  const parts: string[] = [];
  if (c.kind === "document" && c.file_type === "text") parts.push("文字檔");
  else parts.push(fileTypeLabel(c.file_type));
  if (c.page_count) parts.push(`${c.page_count} 頁`);
  else if (hasText && c.paragraph_count > 0) parts.push(`${c.paragraph_count} 段`);
  if (hasText && c.word_count > 0) parts.push(aboutWords(c.word_count));
  // While Manna reads a scan, the badge says so; 「沒有可選取的文字」 would soon be wrong.
  if (c.text_status === "no_text" && !ocrOpen(c.ocr)) parts.push(NO_SELECTABLE_TEXT);
  if (c.text_status === "failed") parts.push("文字讀不出來");
  return parts;
}

/** 「英文指示」, 「中英並用指示」. */
export const langLabel = (lang: string) => (lang ? `${lang}指示` : "");

