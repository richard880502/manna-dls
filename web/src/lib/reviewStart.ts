// 「幫我檢核初稿」 in the home page's chat window (issue #321): the words it asks, and the draft it
// keeps per history entry so Back — or 回上一步 — finds the questions again where they were.
import type { DraftUploadNote, MaterialDetail } from "../api/types";
import type { MaterialChoice } from "../api/types";
import { readJson, writeJson, writeStored } from "./storage";

/** The kept draft's storage keys, one per history entry (like the home page's drafts). */
const REVIEW_DRAFT_PREFIX = "manna_review_start:";

export const REVIEW_NAME = "幫我檢核初稿";
export const REVIEW_INTRO = "用 SIOP 檢核自己寫的學習單。這是給你的建議，不是評分。";
export const REVIEW_DRAFT_Q = "要檢核的初稿在哪裡？";
export const REVIEW_ARTICLE_Q = "這份初稿配的是哪一篇課文？";
export const REVIEW_CONFIRM_Q = "可以開始檢核了";
export const REVIEW_GO = "開始檢核";
export const REVIEW_GOING = "送出中…";
export const REVIEW_PASTE = "貼上初稿";
export const REVIEW_UPLOAD = "上傳 Word／PDF";
export const HINT_REVIEW_PASTE = "直接貼上學習單的文字";
export const HINT_REVIEW_UPLOAD = "依大題分成區塊，表格整張算一塊";
export const REVIEW_PASTE_USE = "用這份初稿";
export const REVIEW_PASTED = "貼上的初稿";
export const ROW_DRAFT = "初稿";
export const REVIEW_HISTORY_LINK = "看以前檢核過的初稿";
export const REVIEW_UNREADABLE = "這份檔案沒有完整的可讀文字，請換一份檔案或貼上初稿。";
export const REVIEW_WRONG_FILE = "請選 Word（.docx）或 PDF 檔。";
export const REVIEW_UNIT_LABEL = "對照單元";
export const REVIEW_UNIT_NONE = "不指定單元";
export const REVIEW_UNIT_HINT = "選了單元，就會用該單元已填寫的 CoRe 對照目標、教學流程和評量。";

/** The labels of the paste dialog and of the file the teacher picks. */
export const REVIEW_TITLE_LABEL = "初稿標題";
export const REVIEW_TITLE_OPTIONAL = "可以不填";
export const REVIEW_TEXT_LABEL = "初稿文字";
export const REVIEW_TEXT_HINT = "空一行會開始新區塊。初稿最多 16,000 字。";
export const REVIEW_FILE_LABEL = "初稿檔案（.docx 或 .pdf）";
export const REVIEW_UPLOADING = "上傳初稿中…";
export const REVIEW_UNIT_OPTIONAL = "可以不選";

/** Everything the review's questions hold, kept per history entry like the other tools' drafts. */
export interface ReviewDraft {
  method: "paste" | "upload" | null;
  title: string;
  draft: string;
  source: MaterialDetail | null;
  draftNote: DraftUploadNote | null;
  article: MaterialChoice | null;
  /** The paragraphs used of a library article (null: all of it), and the 大題 they are (#676). */
  selection: string[] | null;
  selectionLabel: string | null;
  /** The unit select's value, "" = none. */
  unit: string;
  /** Words typed in the window's composer before this tool: carried along, never sent. */
  text: string;
}

export const emptyReviewDraft = (): ReviewDraft => ({
  method: null,
  title: "",
  draft: "",
  source: null,
  draftNote: null,
  article: null,
  selection: null,
  selectionLabel: null,
  unit: "",
  text: "",
});

/** A stored value is taken only when it looks like a kept draft (anything else reads as none). */
function asReviewDraft(value: unknown): ReviewDraft | null {
  if (!value || typeof value !== "object") return null;
  const v = value as Partial<ReviewDraft>;
  return {
    ...emptyReviewDraft(),
    method: v.method === "paste" || v.method === "upload" ? v.method : null,
    title: typeof v.title === "string" ? v.title : "",
    draft: typeof v.draft === "string" ? v.draft : "",
    source: v.source && typeof v.source === "object" ? v.source : null,
    draftNote: v.draftNote && typeof v.draftNote === "object" ? v.draftNote : null,
    article: v.article && typeof v.article === "object" ? v.article : null,
    selection: Array.isArray(v.selection) ? v.selection : null,
    selectionLabel: typeof v.selectionLabel === "string" ? v.selectionLabel : null,
    unit: typeof v.unit === "string" ? v.unit : "",
    text: typeof v.text === "string" ? v.text : "",
  };
}

export const saveReviewDraft = (locationKey: string, draft: ReviewDraft): void => {
  writeJson(REVIEW_DRAFT_PREFIX + locationKey, draft, "session");
};

export const loadReviewDraft = (locationKey: string): ReviewDraft | null =>
  asReviewDraft(readJson(REVIEW_DRAFT_PREFIX + locationKey, "session"));

/** Called when the teacher leaves the tool: the entry's window is no longer on the review. */
export const clearReviewDraft = (locationKey: string): void => {
  writeStored(REVIEW_DRAFT_PREFIX + locationKey, null, "session");
};
