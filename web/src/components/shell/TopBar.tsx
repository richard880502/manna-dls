import { Lupine } from "./Lupine";
import type { Ref } from "react";
import { Link } from "react-router";
import { Icon } from "../Icon";
import { AccountMenu } from "./AccountMenu";
import { Greeting } from "./Greeting";
import { NotificationBell } from "./NotificationBell";

/**
 * The top bar. Wide screens: the home page's greeting on the left; the tools on the right (the
 * bell, the 我的備課偏好 gear, the account menu). Narrow screens: ☰ (opens the sidebar drawer) and the wordmark on
 * the left, the same tools on the right. A page that takes the bar over (the in-class console)
 * fills `slotRef`'s box; the sidebar, ☰ and the tools then step aside (shell.css).
 */
export function TopBar({
  frame,
  menuRef,
  sidebarId,
  drawerOpen,
  onToggleDrawer,
  slotRef,
  greeting,
}: {
  /** The page frame's class (is-wide, …): the bar lines up with the page below it. */
  frame: string;
  menuRef: Ref<HTMLButtonElement>;
  sidebarId: string;
  drawerOpen: boolean;
  onToggleDrawer: () => void;
  slotRef: Ref<HTMLDivElement>;
  /** Show the greeting (the home page, on a wide screen). */
  greeting: boolean;
}) {
  return (
    <header className={`shell-top${frame}`}>
      <div className="shell-top-inner">
        <button
          ref={menuRef}
          type="button"
          className="side-icon-button shell-menu"
          aria-label="選單"
          aria-expanded={drawerOpen}
          aria-controls={sidebarId}
          onClick={onToggleDrawer}
        >
          <Icon name="menu" />
        </button>
        <Link className="brand shell-brand" to="/" aria-label="Manna 首頁">
          <Lupine className="side-lupine" />
          <span className="wordmark">manna</span>
        </Link>
        {greeting && <Greeting className="top-greeting" />}
        <div className="top-slot" ref={slotRef} />
        <div className="top-tools">
          <NotificationBell />
          <Link className="top-tool" to="/settings/preferences" aria-label="我的備課偏好" title="我的備課偏好">
            <Icon name="settings" />
          </Link>
          <AccountMenu />
        </div>
      </div>
    </header>
  );
}
