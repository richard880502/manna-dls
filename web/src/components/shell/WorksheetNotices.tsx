import { useEffect, useRef, useState, type MouseEvent } from "react";
import { Link } from "react-router";
import type { NotificationItem } from "../../api/types";
import { notificationLine, useNotifications } from "../../lib/notifications";
import { dismissNotice, openHere, useWorksheetNotices } from "../../lib/worksheetNotices";
import { Icon } from "../Icon";
import "./notifications.css";

/** How long a notice stays while it can be seen and nobody is on it. */
const NOTICE_MS = 20_000;

/** The pop-ups saying a worksheet is done (#631); the bell keeps the record. */
export function WorksheetNotices({ hidden }: { hidden: boolean }) {
  const notices = useWorksheetNotices();
  return (
    // Always there, so a screen reader hears what is added to it.
    <div className="ws-notices" role="region" aria-label="學習單完成通知" aria-live="polite">
      {!hidden && notices.map((item) => <Notice key={item.id} item={item} />)}
    </div>
  );
}

function Notice({ item }: { item: NotificationItem }) {
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const [away, setAway] = useState(() => document.visibilityState === "hidden");
  const left = useRef(NOTICE_MS);
  const paused = hovered || focused || away;
  const { text, to } = notificationLine(item);
  const { markRead } = useNotifications();
  const worksheetId = item.payload.worksheet_id!;

  useEffect(() => {
    const onVisibility = () => setAway(document.visibilityState === "hidden");
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, []);
  useEffect(() => {
    if (paused) return undefined;
    const started = Date.now();
    const timer = setTimeout(() => dismissNotice(item.id), left.current);
    return () => {
      clearTimeout(timer);
      left.current -= Date.now() - started;
    };
  }, [paused, item.id]);

  // Opened or closed by hand, she has seen it: the bell's badge goes now. One that times out stays unread.
  const seen = () => void markRead({ ids: [item.id] });

  function close() {
    seen();
    dismissNotice(item.id);
  }

  function onOpen(event: MouseEvent) {
    seen();
    // A new tab or window is the browser's business.
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    dismissNotice(item.id);
    if (openHere(worksheetId)) event.preventDefault();
  }

  return (
    <div
      className="ws-notice"
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      onFocus={() => setFocused(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setFocused(false);
      }}
    >
      <Icon name="worksheet" />
      <div className="ws-notice-words">
        <p>{text}</p>
        <Link className="ws-notice-open" to={to!} onClick={onOpen}>
          打開學習單
        </Link>
      </div>
      <button type="button" className="ws-notice-close" aria-label="關閉通知" onClick={close}>
        <Icon name="close" />
      </button>
    </div>
  );
}
