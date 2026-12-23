export type NotificationKind = "borrowed" | "sticker" | "reflection_due" | "core_revision_due" | "cards_launched" | "share_names_changed" | "worksheet_ready" | "announcement";

/** What the page needs to draw a line and link on: never who borrowed or gave a sticker. */
export interface NotificationPayload {
  worksheet_id?: number;
  title?: string;
  /** sticker：送的是哪一張（預設代號）；舊通知沒有 */ sticker?: string;
  run_id?: number;
  unit_id?: number;
  unit_title?: string;
  lesson_title?: string;
  ended_at?: string;
  /** share_names_changed：她的公開名稱（沒有時是 null） */
  public_name?: string | null;
  /** worksheet_ready：學習單在哪一則備課裡做的（沒有時是 null）（#547） */
  prep_session_id?: number | null;
  /** announcement：是哪一則公告 */
  announcement_id?: number;
}

export interface NotificationItem {
  id: number;
  kind: NotificationKind;
  payload: NotificationPayload;
  created_at: string;
  read_at: string | null;
}

export interface NotificationList {
  items: NotificationItem[];
  unread: number;
}
