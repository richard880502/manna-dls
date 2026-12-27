/**
 * 服務條款 (issue #710). The version is the day the text last changed; an account keeps the version
 * it was registered with, so change `TERMS_VERSION` whenever `TERMS` changes.
 */
export const TERMS_VERSION = "2026-12-28";

export interface TermsPart {
  title: string;
  points: string[];
}

export const TERMS: readonly TermsPart[] = [
  {
    title: "帳號",
    points: [
      "Manna DLS 是國科會蔓娜計畫的研究型備課平台，提供給高中職英文教師使用。",
      "請用自己的 Google 帳戶登入，不要把帳號借給別人。",
    ],
  },
  {
    title: "你放進來的內容",
    points: [
      "你上傳的教材和寫的內容，權利仍然屬於你或原作者。我們只在提供備課功能需要時儲存和處理，包括交給 AI 模型產生結果。",
      "請只上傳你有權使用的教材。",
      "請不要放學生的姓名、照片、健康或家庭狀況等個人資料。",
    ],
  },
  {
    title: "分享給其他老師",
    points: [
      "要不要分享由你決定。分享後，其他老師可以看到這份內容；你開放改編的，他們可以改成自己的版本。",
      "你可以隨時取消分享。別人在那之前做好的版本會留在他們那裡。",
      "請不要分享侵害著作權、不當或含有他人個資的內容。我們可以隱藏這樣的內容。",
    ],
  },
  {
    title: "AI 產生的內容",
    points: ["AI 可能寫錯。學習單、答案和建議在給學生使用之前，請自己看過，要不要採用由你決定。"],
  },
  {
    title: "服務的變動",
    points: [
      "這是研究計畫的平台，功能可能調整、暫停或結束。重要的學習單請自己匯出一份保存。",
      "違反這份條款的帳號，我們可以停用。",
      "你可以隨時寫信給我們，要求刪除帳號。",
    ],
  },
  {
    title: "研究使用另外問你",
    points: ["同意這份條款，不等於同意把你的資料用於研究。研究使用會另外問你，不同意也能正常使用平台。"],
  },
  {
    title: "條款修改",
    points: ["修改時會更新這一頁的日期。影響你權利的修改，我們會在平台上公告。"],
  },
];
