import { useLayoutEffect, useState, type CSSProperties } from "react";
import { Link, useNavigate } from "react-router";
import { PREP_ENTRIES, type StartTool } from "../../lib/create";
import { Icon } from "../Icon";
import { useMediaQuery } from "../../lib/useMediaQuery";
import { usePopover } from "../Popover";

/** From here the sidebar can be a rail beside the page; on a phone it is a drawer, never a rail. */
const WIDE_QUERY = "(min-width: 56.25rem)";

/**
 * 「＋新增備課」: opens a menu of the four ways into prepping (PREP_ENTRIES, the same four as the
 * home page's cards). A tool goes to the home page with it selected and the composer open;
 * 幫我檢核初稿 goes to the draft-review page. The panel is fixed to the screen (the sidebar scrolls
 * and would clip it), beside the button when the sidebar is folded to icons.
 */
export function NewPrepMenu({ collapsed, onNavigate }: { collapsed: boolean; onNavigate?: () => void }) {
  const menu = usePopover();
  const navigate = useNavigate();
  const wide = useMediaQuery(WIDE_QUERY);
  const rail = collapsed && wide;
  const [placeAt, setPlaceAt] = useState<CSSProperties>({});
  const { open, close, triggerRef, rootRef } = menu;

  useLayoutEffect(() => {
    if (!open) return;
    const rect = triggerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setPlaceAt(
      rail
        ? { left: rect.right + 8, top: rect.top, width: "15rem" }
        : { left: rect.left, top: rect.bottom + 6, width: rect.width },
    );
  }, [open, rail, triggerRef]);

  const done = () => {
    close();
    onNavigate?.();
  };

  return (
    <div className="new-prep" ref={rootRef} onBlur={menu.onBlur}>
      <button
        type="button"
        ref={triggerRef}
        className="new-prep-button"
        aria-expanded={open}
        aria-controls="new-prep-menu"
        title={collapsed ? "新增備課" : undefined}
        onClick={menu.toggle}
      >
        <Icon name="plus" />
        <span className="side-label">新增備課</span>
      </button>
      {open && (
        <ul className="new-prep-panel" id="new-prep-menu" aria-label="新增備課" style={placeAt}>
          {PREP_ENTRIES.map((entry) => {
            const tool = entry.tool;
            return (
            <li key={entry.id}>
              {tool === null ? (
                <Link className={`new-prep-item is-${entry.tone}`} to="/draft-reviews" onClick={done}>
                  <span className="new-prep-title">{entry.title}</span>
                  <span className="new-prep-sub">{entry.subtitle}</span>
                </Link>
              ) : (
                <button
                  type="button"
                  className={`new-prep-item is-${entry.tone}`}
                  onClick={() => {
                    done();
                    navigate("/", { state: { startTool: tool } satisfies StartTool });
                  }}
                >
                  <span className="new-prep-title">{entry.title}</span>
                  <span className="new-prep-sub">{entry.subtitle}</span>
                </button>
              )}
            </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
