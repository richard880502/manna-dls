import { useState } from "react";
import { useLocation, useSearchParams } from "react-router";
import { api } from "../../api/client";
import type { Announcement } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { useNotifications } from "../../lib/notifications";
import { useLoad } from "../../lib/useLoad";
import { AnnouncementDialog } from "./AnnouncementDialog";

const PARAM = "announcement";

// Closed since the app was loaded, per teacher: not opened again by itself even if telling the
// server failed. The next load of the app asks again.
const closed = new Set<string>();

/**
 * The home page's announcements: the unseen pop-ups by themselves, or the one a bell line asked
 * for (`?announcement=`). `held` while another window has the screen.
 */
export function HomeAnnouncements({ held }: { held: boolean }) {
  const { teacher } = useApp();
  const { reload } = useNotifications();
  const location = useLocation();
  const [params, setParams] = useSearchParams();
  const asked = params.get(PARAM);
  // A visit that began at a bell line shows only what was asked for.
  const [fromBell] = useState(asked !== null);
  const [, setClosings] = useState(0);
  const waiting = useLoad(() => api.announcements(), undefined, { enabled: !fromBell, optional: true });
  // Read again for every press of a bell line: it may be newer than the first read.
  const linked = useLoad(() => api.announcements(), location.key, { enabled: asked !== null, optional: true });

  const key = (item: Announcement) => `${teacher?.id}:${item.id}`;
  const shown = asked === null
    ? waiting.data?.items.filter((item) => item.popup && !item.seen && !closed.has(key(item))) ?? []
    : linked.data?.items.filter((item) => String(item.id) === asked) ?? [];

  function close() {
    shown.forEach((item) => closed.add(key(item)));
    setClosings((n) => n + 1);
    if (shown.length > 0) {
      // A failure says nothing: they are still unseen and come again another time.
      void api.announcementsSeen(shown.map((item) => item.id)).then(reload, () => {});
    }
    if (asked !== null) {
      setParams((current) => {
        const next = new URLSearchParams(current);
        next.delete(PARAM);
        return next;
      }, { replace: true });
    }
  }

  const ready = asked === null ? shown.length > 0 : linked.data !== null;
  if (held || !ready) return null;
  return <AnnouncementDialog announcements={shown} onClose={close} />;
}
