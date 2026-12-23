/** What a teacher is shown: `GET /api/announcements`. */
export interface Announcement {
  id: number;
  title: string;
  /** Plain text; line breaks are meant. */
  body: string;
  /** Also shown in a window on the home page, not only in the bell. */
  popup: boolean;
  published_at: string;
  seen: boolean;
}

export type AnnouncementStatus = "draft" | "published" | "withdrawn";

/** The same as administrators see it: `GET /api/admin/announcements`. */
export interface AdminAnnouncement {
  id: number;
  title: string;
  body: string;
  popup: boolean;
  status: AnnouncementStatus;
  created_at: string;
  updated_at: string;
  published_at: string | null;
  /** accounts it was sent to, and how many of them have seen it */
  recipients: number;
  seen: number;
}

export interface AnnouncementInput {
  title: string;
  body: string;
  popup: boolean;
}
