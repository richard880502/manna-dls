import { useId, useLayoutEffect, useState, type CSSProperties } from "react";
import { Link } from "react-router";
import { PREP_ENTRIES } from "../../lib/create";
import { startLink } from "../../lib/start";
import { Icon } from "../Icon";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { usePopover } from "../Popover";

/** From here the sidebar can be a rail beside the page; on a phone it is a drawer, never a rail. */
const WIDE_QUERY = "(min-width: 56.25rem)";

/**
 * 「＋新增備課」: opens a menu of the four ways into prepping (PREP_ENTRIES, the same four as the
 * home page's cards). Each entry links to its own path, /start/:tool, which opens the home page's
 * chat window on that tool (#321). The panel never covers the sidebar's navigation (#567): on a wide
 * screen it is fixed to the right of the whole sidebar (the sidebar scrolls and would clip it); in
 * the drawer on a phone it sits in the column under the button and pushes the navigation down. The
 * `page` variant is the 我的備課 page's button, with its panel fixed under it.
 */
export function NewPrepMenu({
  collapsed = false,
  onNavigate,
  variant = "sidebar",
}: {
  collapsed?: boolean;
  onNavigate?: () => void;
  variant?: "sidebar" | "page";
}) {
  const menu = usePopover();
  const menuId = useId();
  const wide = useMediaQuery(WIDE_QUERY);
  const page = variant === "page";
  const inline = !page && !wide;
  const [placeAt, setPlaceAt] = useState<CSSProperties>({});
  const { open, close, triggerRef, rootRef } = menu;

  useLayoutEffect(() => {
    if (!open) return;
    const rect = triggerRef.current?.getBoundingClientRect();
    if (!rect) return;
    if (page) {
      setPlaceAt({ top: rect.bottom + 6, right: window.innerWidth - rect.right, width: "15rem" });
    } else if (wide) {
      const sidebar = triggerRef.current?.closest(".sidebar");
      const left = (sidebar?.getBoundingClientRect().right ?? rect.right) + 8;
      setPlaceAt({ left, top: rect.top, width: "15rem" });
    } else {
      setPlaceAt({});
    }
  }, [open, page, wide, triggerRef]);

  const done = () => {
    close();
    onNavigate?.();
  };

  return (
    <div className={page ? "new-prep is-page" : "new-prep"} ref={rootRef} onBlur={menu.onBlur}>
      {page ? (
        <button
          type="button"
          ref={triggerRef}
          className="primary-button"
          aria-expanded={open}
          aria-controls={menuId}
          onClick={menu.toggle}
        >
          新增備課
        </button>
      ) : (
        <button
          type="button"
          ref={triggerRef}
          className="new-prep-button"
          aria-expanded={open}
          aria-controls={menuId}
          title={collapsed ? "新增備課" : undefined}
          onClick={menu.toggle}
        >
          <Icon name="plus" />
          <span className="side-label">新增備課</span>
        </button>
      )}
      {open && (
        <ul
          className={inline ? "new-prep-panel is-inline" : "new-prep-panel"}
          id={menuId}
          aria-label="新增備課"
          style={placeAt}
        >
          {PREP_ENTRIES.map((entry) => (
            <li key={entry.id}>
              <Link
                className={`new-prep-item is-${entry.tone}`}
                {...startLink(entry.tool)}
                onClick={done}
              >
                <span className="new-prep-title">{entry.title}</span>
                <span className="new-prep-sub">{entry.subtitle}</span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
