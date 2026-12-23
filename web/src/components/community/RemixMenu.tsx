import { useEffect, useId, useRef } from "react";
import { Icon } from "../Icon";
import { usePopover } from "../Popover";
import { REMIX_SOME, REMIX_WHOLE } from "./labels";

/**
 * 拿來改 on a tile: one button, and a small menu that asks how much to take, the whole worksheet or
 * some of its blocks. It opens upward over the tile's cover (community.css).
 */
export function RemixMenu({ busy, onWhole, onSome }: { busy: boolean; onWhole: () => void; onSome: () => void }) {
  const ids = useId();
  const { open, toggle, close, rootRef, triggerRef, onBlur } = usePopover();
  const panelRef = useRef<HTMLDivElement>(null);
  // The panel is above the tile's buttons, so its top can be off the screen.
  useEffect(() => {
    if (open) panelRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [open]);

  const choose = (act: () => void) => {
    // Focus goes back to the trigger first, so a dialog returns focus there when it closes.
    close();
    triggerRef.current?.focus();
    if (!busy) act();
  };
  const item = (key: string, title: string, about: string, act: () => void, dialog?: boolean) => (
    <button
      type="button"
      className="popover-item"
      aria-labelledby={`${ids}-${key}`}
      aria-describedby={`${ids}-${key}-about`}
      aria-haspopup={dialog ? "dialog" : undefined}
      aria-disabled={busy || undefined}
      onClick={() => choose(act)}
    >
      <span id={`${ids}-${key}`} className="com-remix-title">
        {title}
      </span>
      <span id={`${ids}-${key}-about`} className="com-remix-about">
        {about}
      </span>
    </button>
  );

  return (
    <div className="popover-root com-remix" ref={rootRef} onBlur={onBlur}>
      <button
        ref={triggerRef}
        type="button"
        className="primary-button"
        aria-expanded={open}
        aria-controls={`${ids}-ways`}
        aria-disabled={busy || undefined}
        onClick={() => {
          if (!busy) toggle();
        }}
      >
        拿來改
        <Icon name="chevron" />
      </button>
      {open && (
        <div ref={panelRef} className="popover com-remix-popover" id={`${ids}-ways`} role="group" aria-label="要拿多少">
          {item("whole", REMIX_WHOLE, "複製一份成為你的學習單，原版會加入「我的收藏」", onWhole)}
          {item("some", REMIX_SOME, "勾選想用的大題，可以和其他學習單的合成一份", onSome, true)}
        </div>
      )}
    </div>
  );
}
