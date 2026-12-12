import { createContext, useContext, useState, type ReactNode, type Ref } from "react";
import { Link, useLocation } from "react-router";
import type { Home } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { Icon, type IconName } from "../Icon";
import { Lupine } from "./Lupine";
import { NewPrepMenu } from "./NewPrepMenu";
import { SearchPalette } from "./SearchPalette";
import { AboutMeSlot } from "./slots";

/** 課程反思's address: the record list showing only the runs whose 課後補寫 is still to do. */
export const REFLECTIONS_PATH = "/record?show=reflection";

/**
 * Where a link stands relative to the page: "page" on the page itself, "true" on a page inside it
 * (a session inside 備課, a unit inside 班級與課例), otherwise nothing.
 */
type Current = "page" | "true" | undefined;

const inside = (exact: boolean, within: boolean): Current => (exact ? "page" : within ? "true" : undefined);

/**
 * The sidebar is folded to icons. Only then does a link carry a hover tooltip with its name: with
 * the words showing, a tooltip only repeats them and pops up over the next items.
 */
const IconsOnly = createContext(false);

/** The pages inside 更多 (教材與範本, 班級與課例). */
const inMore = (p: string) =>
  p.startsWith("/classes") ||
  p.startsWith("/units") ||
  p.startsWith("/lessons") ||
  p === "/materials" ||
  p === "/reference" ||
  p.startsWith("/templates");

function SideLink({
  to,
  icon,
  label,
  current,
  count,
  badge,
}: {
  to: string;
  icon: IconName;
  label: string;
  current: Current;
  /** A quiet number after the name (how many there are). */
  count?: number | undefined;
  /** A small purple number: something is waiting. */
  badge?: { value: number; hint: string } | undefined;
}) {
  const iconsOnly = useContext(IconsOnly);
  return (
    <li>
      <Link className="side-link" to={to} aria-current={current} title={iconsOnly ? label : undefined}>
        <Icon name={icon} />
        <span className="side-label">{label}</span>
        {count !== undefined && count > 0 && (
          <>
            {" "}
            <span className="side-count">{count}</span>
          </>
        )}
        {badge && badge.value > 0 && (
          <>
            {" "}
            <span className="side-badge">
              {badge.value}
              <span className="sr-only"> {badge.hint}</span>
            </span>
          </>
        )}
      </Link>
    </li>
  );
}

/** A small label over a list of links (not a heading: the page's own headings stay the page's). */
function SideSection({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  return (
    <div className="side-section">
      <p className="side-heading side-label" id={id}>
        {label}
      </p>
      <ul className="side-list" aria-labelledby={id}>
        {children}
      </ul>
    </div>
  );
}

/**
 * A group that folds: 更多 (folded unless the page is inside it). With the words showing, its
 * toggle reads like the small labels over the other groups; on the icon rail it is a ··· button.
 */
function SideGroup({
  id,
  icon,
  label,
  open,
  onToggle,
  children,
}: {
  id: string;
  icon: IconName;
  label: string;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}) {
  const iconsOnly = useContext(IconsOnly);
  return (
    <li className="side-group">
      <button
        type="button"
        className="side-link side-group-toggle"
        aria-expanded={open}
        aria-controls={id}
        title={iconsOnly ? label : undefined}
        onClick={onToggle}
      >
        <Icon name={icon} className="side-rail-icon" />
        <span className="side-label">{label}</span>
        <Icon name="chevron" className="side-chevron" />
      </button>
      <div id={id} className="side-sublist" hidden={!open}>
        {children}
      </div>
    </li>
  );
}

export function Sidebar({
  id,
  ref,
  collapsed,
  nav,
  onToggleCollapsed,
  onCloseDrawer,
}: {
  id: string;
  ref?: Ref<HTMLDivElement>;
  /** Folded to icons (wide screens only). */
  collapsed: boolean;
  /** The counts beside 我的課例 (null until the home data has loaded). */
  nav: Home["nav"] | null;
  onToggleCollapsed: () => void;
  /** Closes the drawer (narrow screens only). */
  onCloseDrawer: () => void;
}) {
  const { communityEnabled } = useApp();
  const { pathname, search } = useLocation();
  const [moreOpen, setMoreOpen] = useState(() => inMore(pathname));
  // Entering a page inside 更多 opens it, so the current page is visible in the list.
  const [seenPath, setSeenPath] = useState(pathname);
  if (seenPath !== pathname) {
    setSeenPath(pathname);
    if (inMore(pathname) && !moreOpen) setMoreOpen(true);
  }

  // 課程反思: its filtered list, and the page where a lesson is written up (課後補寫).
  const writingUp = /^\/runs\/\d+\/review$/.test(pathname);
  const reflections = (pathname === "/record" && new URLSearchParams(search).get("show") === "reflection") || writingUp;

  return (
    <IconsOnly value={collapsed}>
      <div className="sidebar" id={id} ref={ref}>
        <div className="side-head">
          <Link className="brand side-brand" to="/" aria-label="Manna 首頁">
            <Lupine className="side-lupine" />
            <span className="side-label wordmark">manna</span>
          </Link>
          <button
            type="button"
            className="side-icon-button side-collapse"
            aria-label="側邊欄"
            aria-expanded={!collapsed}
            aria-controls={id}
            title={collapsed ? "展開側邊欄" : "收合側邊欄"}
            onClick={onToggleCollapsed}
          >
            <Icon name="collapse" />
          </button>
          <button type="button" className="side-icon-button side-close" aria-label="關閉選單" onClick={onCloseDrawer}>
            <Icon name="close" />
          </button>
        </div>

        <SearchPalette compact={collapsed} />
        <NewPrepMenu collapsed={collapsed} onNavigate={onCloseDrawer} />

        <nav className="side-nav" aria-label="主要導覽">
          <ul className="side-list">
            {/* 新增備課 starts on the home page's cards, so 首頁 is the current item on /create/*. */}
            <SideLink
              to="/"
              icon="home"
              label="首頁"
              current={inside(pathname === "/", pathname.startsWith("/create/"))}
            />
          </ul>

          <SideSection id={`${id}-cases`} label="我的課例">
            <SideLink
              to="/prep"
              icon="workspace"
              label="備課"
              count={nav?.prep_count}
              current={inside(pathname === "/prep", pathname.startsWith("/prep/") || pathname.startsWith("/worksheets"))}
            />
            <SideLink
              to="/record"
              icon="record"
              label="課堂紀錄"
              count={nav?.run_count}
              current={inside(pathname === "/record" && !reflections, pathname.startsWith("/runs/") && !writingUp)}
            />
            <SideLink
              to={REFLECTIONS_PATH}
              icon="edit"
              label="課程反思"
              badge={nav ? { value: nav.reflections_pending, hint: "篇待補寫" } : undefined}
              current={inside(pathname === "/record" && reflections, writingUp)}
            />
          </SideSection>

          {/* 社群 is the PI's research switch: off, nothing about it shows. */}
          {communityEnabled && (
            <SideSection id={`${id}-community`} label="社群">
              <SideLink
                to="/community"
                icon="community"
                label="社群分享"
                current={inside(pathname === "/community", false)}
              />
            </SideSection>
          )}

          <AboutMeSlot collapsed={collapsed} />

          <ul className="side-list side-more">
            <SideGroup id={`${id}-more`} icon="more" label="更多" open={moreOpen} onToggle={() => setMoreOpen((o) => !o)}>
              <SideSection id={`${id}-resources`} label="教材與範本">
                <SideLink
                  to="/materials"
                  icon="library"
                  label="我的教材"
                  current={inside(pathname === "/materials", false)}
                />
                <SideLink
                  to="/reference"
                  icon="reference"
                  label="平台教材"
                  current={inside(pathname === "/reference", false)}
                />
                <SideLink
                  to="/templates"
                  icon="template"
                  label="學習單範本"
                  current={inside(pathname === "/templates", pathname.startsWith("/templates/"))}
                />
              </SideSection>
              <ul className="side-list">
                <SideLink
                  to="/classes"
                  icon="classes"
                  label="班級與課例"
                  current={inside(
                    pathname === "/classes",
                    pathname.startsWith("/classes/") || pathname.startsWith("/units") || pathname.startsWith("/lessons"),
                  )}
                />
              </ul>
            </SideGroup>
          </ul>
        </nav>
      </div>
    </IconsOnly>
  );
}
