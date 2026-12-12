import type { NotificationList } from "./types";
import { get, post } from "./http";

export const notificationsApi = {
  notifications: (limit?: number) => get<NotificationList>("/notifications", { limit }),
  /** `ids` marks those; `upToId` marks everything up to it; neither marks every unread one. */
  readNotifications: (opts: { ids?: number[]; upToId?: number } = {}) =>
    post<{ marked: number; unread: number }>(
      "/notifications/read",
      opts.ids ? { ids: opts.ids } : opts.upToId !== undefined ? { up_to_id: opts.upToId } : {},
    ),
};
