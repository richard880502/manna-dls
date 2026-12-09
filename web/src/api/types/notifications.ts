export type NotificationKind = "borrowed" | "sticker" | "reflection_due" | "core_revision_due" | "cards_launched" | "share_names_changed";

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

/** What `POST /api/notifications/read` answers: how many changed and the unread count left. */
export interface NotificationReadResult {
  marked: number;
  unread: number;
}
