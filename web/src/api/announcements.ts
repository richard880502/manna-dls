import type { Announcement } from "./types";
import { get, post } from "./http";

export const announcementsApi = {
  /** The newest announcements sent to this teacher and still up. */
  announcements: () => get<{ items: Announcement[] }>("/announcements"),
  /** Records that she has seen them; their notifications become read. */
  announcementsSeen: (ids: number[]) => post<{ ok: true }>("/announcements/seen", { ids }),
};
