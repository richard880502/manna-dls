import type { AnchorStatus } from "./materials";
import type { PrepImage } from "./prep";
import type { WorksheetState, WsBlock, WsImageSource, WsImageStatus } from "./worksheet";
import type { QueueInfo } from "./worksheetRequests";

// ---- 學習單：逐區修改與註記（docs/WORKSHEET_BLOCK_EDIT_RESEARCH.md §4–§5）----

/** 註記標在哪裡：整區、標題、作答指示或一題 */
export type WsCommentField = "block" | "title" | "instructions" | "item";

/** 待處理｜已依此修改｜已略過 */
export type WsCommentStatus = "open" | "applied" | "dismissed";

/** 註記現在在學習單的哪裡；lost＝它的區塊或題目已經不在了 */
export interface WsCommentAnchor {
  status: AnchorStatus;
  block_id: string | null;
  item_id: string | null;
  /** 欄位文字中的位置（UTF-16，與瀏覽器選取相同）；整個欄位時是 null */
  start: number | null;
  end: number | null;
}

/** 教師在學習單上的註記：不改學習單，不印、不匯出 */
export interface WorksheetComment {
  id: number;
  worksheet_id: number;
  block_id: string;
  field: WsCommentField;
  item_id: string | null;
  quote: string;
  note: string;
  /** 提供給 AI：逐區修改與重新產生整份時讀得到（預設勾選） */
  share_with_ai: boolean;
  status: WsCommentStatus;
  /** 套用它的那次修改 */
  proposal_id: number | null;
  anchor: WsCommentAnchor;
  created_at: string;
  updated_at: string;
}

export interface CreateWorksheetCommentRequest {
  block_id: string;
  /** 省略：有 item_id 是 item，否則 block */
  field?: WsCommentField;
  item_id?: string;
  start?: number;
  end?: number;
  /** 選取的文字（找不到確切位置時照存，標在整個欄位） */
  quote?: string;
  note?: string;
  share_with_ai?: boolean;
}

export interface UpdateWorksheetCommentRequest {
  note?: string;
  share_with_ai?: boolean;
  status?: "open" | "dismissed";
}

export type PictureOp = "add" | "redraw" | "remove";

/** 提案裡 Manna 想做的圖片動作；`text` 是伺服器寫好的中文，照原樣顯示 */
export interface WsPictureAction {
  action: PictureOp;
  block_id: string;
  slot_id: string;
  text: string;
}

/** 圖片動作做了沒有（採用之後／直接修改之後） */
export interface PictureOutcome {
  action: PictureOp;
  text: string;
  status: "queued" | "removed" | "skipped";
  message: string | null;
}

export type WsProposalStatus = "running" | "proposed" | "accepted" | "rejected" | "stale" | "failed";

export interface WsProposalChange {
  id: string;
  /** removed 的題目在 before 裡 */
  change: "kept" | "modified" | "new" | "removed";
}

/** 鷹架、字詞表、Glossary 裡被修改、新增或刪除的一項（沒變的不列） */
export interface WsProposalExtraChange {
  group: "scaffold" | "word" | "gloss";
  /** 鷹架的 id；字詞表與 Glossary 是字本身（小寫） */
  id: string;
  /** 鷹架的種類（句型框架…）或字 */
  label: string;
  change: "modified" | "new" | "removed";
}

/** Manna 對一個區塊的修改建議：教師按「採用」才寫入學習單 */
export interface WsProposal {
  id: number;
  worksheet_id: number;
  block_id: string;
  status: WsProposalStatus;
  instruction: string;
  comment_ids: number[];
  whole_block: boolean;
  /** 誰要求的：老師按「改這一區」，或 Manna 配合新課文調整（`instruction` 是系統的固定文字，不要顯示） */
  origin: "teacher" | "compose_adapt";
  /** 這一區第幾次請 Manna 改 */
  round: number;
  reply: string;
  /** failed／stale 的原因 */
  error: string | null;
  base_version_no: number;
  /** 送給 Manna 時的區塊 */
  before: WsBlock;
  /** 改好的區塊（proposed 之後才有） */
  block: WsBlock | null;
  changes: {
    title: boolean;
    instructions: boolean;
    items: WsProposalChange[];
    /** 鷹架、字詞表、Glossary 的修改 */
    extras: WsProposalExtraChange[];
  } | null;
  /** 按「採用」後才會畫圖或移除圖片 */
  picture_actions: WsPictureAction[];
  /** 還在排隊時才有 */
  queue?: QueueInfo;
  /** 這次修改附上的圖片 */
  images: PrepImage[];
  interaction_id: number | null;
  accepted_version_no: number | null;
  created_at: string;
  finished_at: string | null;
  decided_at: string | null;
  /** 採用後又按「復原」的時間 */
  undone_at: string | null;
  /** 「再改一次」留下的同一輪較早的建議（舊的在前）；每一次都還可以採用；沒有較早的建議時省略 */
  earlier?: WsProposal[];
}

export interface ReviseWorksheetBlockRequest {
  instruction?: string;
  comment_ids?: number[];
  /** 可以動到這一區的其他題 */
  whole_block?: boolean;
  /** 先用 POST /prep-sessions/:id/images 上傳的圖片 */
  image_ids?: number[];
}

// ---- 修改歷程（docs/API.md「修改歷程與採用過往的版本」）----

export type WsHistoryKind =
  | "original"
  | "proposal_adopted"
  | "proposal_rejected"
  | "regenerate"
  | "prep_revise"
  | "vocabulary"
  | "manual"
  | "pictures"
  | "undo"
  | "restore";

/** 某一步裡一個圖片位置的圖（`done` 才有 image_id） */
export interface WsHistoryPicture {
  slot_id: string;
  image_id: number | null;
  status: WsImageStatus | "none";
  source: WsImageSource;
  purpose_zh: string;
}

export interface WsHistoryStep {
  kind: WsHistoryKind;
  /** 伺服器寫好的白話名稱，照原樣顯示 */
  label: string;
  at: string;
  /** 學習單的第幾版（版本的一步）；沒採用的提案沒有 */
  version_no: number | null;
  proposal_id: number | null;
  /** 這一區現在就是這個樣子 */
  current: boolean;
  /** 一行說明（問了什麼、Manna 說了什麼） */
  detail: string;
  /** 併進這一步的較早版本（連續的手動修改） */
  merged_version_nos: number[];
  /** 採用過的提案後來被復原 */
  undone: boolean;
  /** 沒採用的提案，後來從歷程採用，寫成第幾版 */
  adopted_later_version_no: number | null;
  /** 這一步的區塊（提案則是它會寫成的區塊） */
  block: WsBlock;
  /** 這一步各圖片位置的圖；這一步沒留下圖片紀錄時是 null */
  pictures: WsHistoryPicture[] | null;
  /** 提案還沒做的圖片動作（採用時才會畫） */
  picture_actions: { action: PictureOp; slot_id: string; text: string }[];
  adopt: {
    possible: boolean;
    clean: boolean;
    /** 這個提案是根據比較早的內容改的 */
    warn_older: boolean;
    /** 採用時會請產圖模型畫圖 */
    draws_pictures: boolean;
    pictures_unknown: boolean;
    reason: string | null;
  };
}

export interface WsBlockHistory {
  block_id: string;
  version_no: number;
  /** Manna 正在產生或修改：暫時不能採用 */
  busy: boolean;
  /** 新的在前 */
  steps: WsHistoryStep[];
}

export interface AdoptWsBlockVersionRequest {
  version_no?: number;
  proposal_id?: number;
}

export interface WsBlockAdopted {
  version_no: number;
  kind: "version" | "proposal";
  pictures: PictureOutcome[];
  worksheet: WorksheetState;
}

export interface WsProposalAccepted {
  proposal: WsProposal;
  worksheet: WorksheetState;
  /** 圖片動作的結果 */
  pictures: PictureOutcome[];
}

/** GET /api/worksheets/{id}/compose-adaptation：請 Manna 配合新課文調整做到哪裡（不是這樣合成的學習單回 null） */
export interface ComposeAdaptation {
  /** cancelled：按了「停止調整」；還在改的那一區仍會完成 */
  status: "running" | "done" | "cancelled";
  /** 結束了（停止後最後一區也完成了）：不用再輪詢 */
  finished: boolean;
  total: number;
  pending: number;
  running_block_id: string | null;
  /** 已調整並寫進學習單的區數 */
  adjusted: number;
  /** 沒有成功的區，內容維持原樣 */
  failed: number;
  failed_block_ids: string[];
  /** 沒有調整的區（被刪掉了，或停止前還沒輪到） */
  skipped: number;
}
