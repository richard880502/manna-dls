import { useId, useState } from "react";
import { Link } from "react-router";
import { notificationLine, stickerLineParts, useNotifications } from "../../lib/notifications";
import { relativeTime } from "../../lib/time";
import { useNow } from "../../lib/useNow";
import { usePopover } from "../Popover";
import { StickerFace } from "../community/StickerRow";
import "./notifications.css";

/** The bell's line icon, kept here until the shared icon set has one. */
function BellIcon() {
  return (
    <svg
      className="ui-icon"
      viewBox="0 0 24 24"
      width="20"
      height="20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0" />
    </svg>
  );
}

/**
 * 通知鈴鐺: sits at the top right. A red badge counts the unread ones; opening the list marks what
 * it shows as read (the lines that were new stay highlighted until it closes).
 */
export function NotificationBell() {
  const { items, unread, markRead } = useNotifications();
  const { open, toggle, close, rootRef, triggerRef, onBlur } = usePopover();
  const panelId = useId();
  const [now, refreshNow] = useNow(open, 60_000);
  const [fresh, setFresh] = useState<ReadonlySet<number>>(new Set());

  function onToggle() {
    if (!open) {
      const upToId = items.reduce((max, n) => (n.id > max ? n.id : max), 0);
      refreshNow();
      setFresh(new Set(items.filter((n) => n.read_at === null).map((n) => n.id)));
      if (upToId > 0) void markRead({ upToId });
    }
    toggle();
  }

  const label = unread > 0 ? `通知，${unread} 則未讀` : "通知";
  return (
    <div className="popover-root bell" ref={rootRef} onBlur={onBlur}>
      <button
        type="button"
        ref={triggerRef}
        className="top-tool bell-button"
        aria-label={label}
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        onClick={onToggle}
      >
        <BellIcon />
        {unread > 0 && (
          <span className="bell-badge" aria-hidden="true">
            {unread > 9 ? "9+" : unread}
          </span>
        )}
      </button>
      {open && (
        <div className="popover bell-panel" id={panelId} role="region" aria-label="通知">
          {items.length === 0 ? (
            <>
              <p className="bell-empty">還沒有通知。</p>
              <p className="quiet-note">學習單做好、有人收藏或回覆你的分享時，會通知你。</p>
            </>
          ) : (
            <ul className="bell-list">
              {items.map((item) => {
                const { text, to } = notificationLine(item);
                const parts = stickerLineParts(item);
                const body = (
                  <>
                    <span className="bell-text">
                      {parts ? (
                        <>
                          {parts.before}
                          <StickerFace sticker={parts.sticker} small />
                          {parts.after}
                        </>
                      ) : (
                        text
                      )}
                    </span>
                    <time className="bell-time" dateTime={item.created_at}>
                      {relativeTime(item.created_at, now)}
                    </time>
                  </>
                );
                return (
                  <li key={item.id} className={fresh.has(item.id) ? "bell-item bell-item-new" : "bell-item"}>
                    {to ? (
                      <Link to={to} className="bell-link" onClick={close}>
                        {body}
                      </Link>
                    ) : (
                      <div className="bell-link">{body}</div>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      )}
    </div>
  );
}
