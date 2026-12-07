export type NotificationKind = "borrowed" | "sticker" | "reflection_due" | "core_revision_due" | "cards_launched";

/** What the page needs to draw a line and link on: never who borrowed or gave a sticker. */
export interface NotificationPayload {
  worksheet_id?: number;
  title?: string;
  run_id?: number;
  unit_id?: number;
  unit_title?: string;
  lesson_title?: string;
  ended_at?: string;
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
