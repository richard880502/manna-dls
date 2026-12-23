import type { Announcement } from "../../api/types";
import { date } from "../../lib/time";
import { Dialog } from "../Dialog";

/** 「更新公告」: all of them in one window. With none, the one asked for is not in the list any more. */
export function AnnouncementDialog({ announcements, onClose }: { announcements: Announcement[]; onClose: () => void }) {
  return (
    <Dialog title="更新公告" className="announcement-dialog" initialFocus=".announcement-title" onClose={onClose}>
      {announcements.length === 0 && <p>找不到這則公告，可能已經收回了。</p>}
      {announcements.map((item) => (
        <article key={item.id} className="announcement-entry">
          {/* Focusable so the window opens at the top of a long list, not at the button under it. */}
          <h3 className="announcement-title" tabIndex={-1}>{item.title}</h3>
          <p className="announcement-date">
            <time dateTime={item.published_at}>{date(item.published_at)}</time>
          </p>
          <p className="announcement-text">{item.body}</p>
        </article>
      ))}
      <button type="button" className="primary-button announcement-done" onClick={onClose}>
        知道了
      </button>
    </Dialog>
  );
}
