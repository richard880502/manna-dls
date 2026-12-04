import { Link } from "react-router";
import type { NotificationItem } from "../../api/types";
import { notificationLine } from "../../lib/notifications";
import { relativeTime } from "../../lib/time";

/** A glyph for each kind: the other teacher stays anonymous, so there is no face to show. */
const GLYPH: Record<NotificationItem["kind"], string> = {
  borrowed: "借",
  sticker: "★",
  reflection_due: "思",
  core_revision_due: "想",
};

/**
 * One 最近動態 line (a colleague borrowed a sheet or gave a sticker): a round mark on the left,
 * the text, and how long ago. It links to the sheet when the notification says which.
 */
export function ActivityItem({ item, now }: { item: NotificationItem; now?: number }) {
  const { text, to } = notificationLine(item);
  const body = (
    <>
      <span className={`activity-mark activity-mark-${item.kind}`} aria-hidden="true">
        {GLYPH[item.kind]}
      </span>
      <span className="activity-text">{text}</span>
      <time className="activity-time" dateTime={item.created_at}>
        {relativeTime(item.created_at, now)}
      </time>
    </>
  );
  return to ? (
    <Link className="activity-item" to={to}>
      {body}
    </Link>
  ) : (
    <div className="activity-item">{body}</div>
  );
}
