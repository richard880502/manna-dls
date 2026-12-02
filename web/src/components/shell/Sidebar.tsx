import { createContext, useContext, useState, type ReactNode, type Ref } from "react";
import { Link, useLocation } from "react-router";
import type { PrepSessionSummary } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { can } from "../../lib/permissions";
import { sessionTitle } from "../../lib/prep";
import { Icon, type IconName } from "../Icon";

/** How many of the latest prep sessions the sidebar lists. */
export const RECENT_IN_SIDEBAR = 3;

/**
 * Where a link stands relative to the page: "page" on the page itself, "true" on a page inside it
 * (a session inside 我的作品, a unit inside 班級與課例), otherwise nothing.
 */
type Current = "page" | "true" | undefined;

const inside = (exact: boolean, within: boolean): Current => (exact ? "page" : within ? "true" : undefined);

/**
 * The sidebar is folded to icons. Only then does a link carry a hover tooltip with its name: with
 * the words showing, a tooltip only repeats them and pops up over the next items.
 */
const IconsOnly = createContext(false);

/** The pages inside 更多 (班級與課例, 上課紀錄). */
const inMore = (p: string) =>
  p.startsWith("/classes") ||
  p.startsWith("/units") ||
  p.startsWith("/lessons") ||
  p === "/record" ||
  p.startsWith("/runs/");

function SideLink({
  to,
  icon,
  label,
  current,
}: {
  to: string;
  icon: IconName;
  label: string;
  current: Current;
}) {
  const iconsOnly = useContext(IconsOnly);
  return (
    <li>
      <Link className="side-link" to={to} aria-current={current} title={iconsOnly ? label : undefined}>
        <Icon name={icon} />
        <span className="side-label">{label}</span>
      </Link>
    </li>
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
      <ul id={id} className="side-sublist" hidden={!open}>
        {children}
      </ul>
    </li>
  );
}

export function Sidebar({
  id,
  ref,
  collapsed,
  sessions,
  onToggleCollapsed,
  onCloseDrawer,
}: {
  id: string;
  ref?: Ref<HTMLDivElement>;
  /** Folded to icons (wide screens only). */
  collapsed: boolean;
  sessions: PrepSessionSummary[] | null;
  onToggleCollapsed: () => void;
  /** Closes the drawer (narrow screens only). */
  onCloseDrawer: () => void;
}) {
  const { teacher, logout, communityEnabled } = useApp();
  const { pathname } = useLocation();
  const [moreOpen, setMoreOpen] = useState(() => inMore(pathname));
  // Entering a page inside 更多 opens it, so the current page is visible in the list.
  const [seenPath, setSeenPath] = useState(pathname);
  if (seenPath !== pathname) {
    setSeenPath(pathname);
    if (inMore(pathname) && !moreOpen) setMoreOpen(true);
  }

  const canKnowledge = can(teacher, "manage_knowledge");
  const canAdminister = can(teacher, "administer");
  const tip = (label: string) => (collapsed ? label : undefined);

  return (
    <IconsOnly value={collapsed}>
      <div className="sidebar" id={id} ref={ref}>
        <div className="side-head">
          <Link className="brand" to="/" aria-label="Manna 首頁">
            <span className="star" aria-hidden="true" />
            <span className="side-label">Manna</span>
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

        <nav className="side-nav" aria-label="主要導覽">
          <ul className="side-list">
            {/* 建立 starts on the home page's tiles, so 首頁 is the current item on /create/*. */}
            <SideLink
              to="/"
              icon="home"
              label="首頁"
              current={inside(pathname === "/", pathname.startsWith("/create/"))}
            />
            <SideLink
              to="/prep"
              icon="workspace"
              label="我的作品"
              current={inside(pathname === "/prep", pathname.startsWith("/prep/") || pathname.startsWith("/worksheets"))}
            />
            {/* 社群 is the PI's research switch: off, nothing about it shows. */}
            {communityEnabled && (
              <SideLink to="/community" icon="community" label="社群" current={inside(pathname === "/community", false)} />
            )}
          </ul>

          {sessions && sessions.length > 0 && (
            <section className="side-recent" aria-labelledby={`${id}-recent`}>
              <h2 className="side-heading" id={`${id}-recent`}>
                最近
              </h2>
              <ul className="side-list">
                {sessions.slice(0, RECENT_IN_SIDEBAR).map((s) => (
                  <li key={s.id}>
                    <Link
                      className="side-link is-recent"
                      to={`/prep/${s.id}`}
                      aria-current={pathname === `/prep/${s.id}` ? "page" : undefined}
                      title={sessionTitle(s)}
                    >
                      <span className="side-label">{sessionTitle(s)}</span>
                    </Link>
                  </li>
                ))}
              </ul>
            </section>
          )}

          {/* A small label, not a heading: the page's own headings stay the page's. */}
          <div className="side-section">
            <p className="side-heading side-label" id={`${id}-resources`}>
              教材與範本
            </p>
            <ul className="side-list" aria-labelledby={`${id}-resources`}>
              <SideLink to="/materials" icon="library" label="我的教材" current={inside(pathname === "/materials", false)} />
              <SideLink to="/reference" icon="reference" label="平台教材" current={inside(pathname === "/reference", false)} />
              <SideLink
                to="/templates"
                icon="template"
                label="學習單範本"
                current={inside(pathname === "/templates", pathname.startsWith("/templates/"))}
              />
            </ul>
          </div>

          <ul className="side-list">
            <SideGroup id={`${id}-more`} icon="more" label="更多" open={moreOpen} onToggle={() => setMoreOpen((o) => !o)}>
              <SideLink
                to="/classes"
                icon="classes"
                label="班級與課例"
                current={inside(
                  pathname === "/classes",
                  pathname.startsWith("/classes/") || pathname.startsWith("/units") || pathname.startsWith("/lessons"),
                )}
              />
              <SideLink
                to="/record"
                icon="record"
                label="上課紀錄"
                current={inside(pathname === "/record", pathname.startsWith("/runs/"))}
              />
            </SideGroup>
          </ul>
        </nav>

        <div className="side-foot">
          <ul className="side-list">
            <SideLink to="/preferences" icon="prefs" label="備課偏好" current={inside(pathname === "/preferences", false)} />
          </ul>
          {/* The project lead's tools, under their own small label like 教材與範本. */}
          {(canKnowledge || canAdminister) && (
            <div className="side-section">
              <p className="side-heading side-label" id={`${id}-admin`}>
                管理
              </p>
              <ul className="side-list" aria-labelledby={`${id}-admin`}>
                {canKnowledge && (
                  <SideLink to="/knowledge" icon="knowledge" label="知識庫" current={inside(pathname === "/knowledge", false)} />
                )}
                {canKnowledge && (
                  <SideLink
                    to="/admin/library"
                    icon="sheets"
                    label="教材與範本管理"
                    current={inside(pathname === "/admin/library", false)}
                  />
                )}
                {canAdminister && (
                  <SideLink to="/admin" icon="admin" label="後台管理" current={inside(pathname === "/admin", false)} />
                )}
                {canAdminister && (
                  <li>
                    <a href="/dashboard" className="side-link" title={tip("研究儀表板")}>
                      <Icon name="chart" />
                      <span className="side-label">研究儀表板</span>
                    </a>
                  </li>
                )}
              </ul>
            </div>
          )}
          <div className="side-user">
            {teacher && (
              <p className="side-user-id" title={tip(teacher.research_id)}>
                <span className="side-avatar" aria-hidden="true">
                  {teacher.research_id.slice(0, 1)}
                </span>
                <span className="side-label">{teacher.research_id}</span>
              </p>
            )}
            <button type="button" className="side-link side-logout" title={tip("登出")} onClick={() => void logout()}>
              <Icon name="logout" />
              <span className="side-label">登出</span>
            </button>
          </div>
        </div>
      </div>
    </IconsOnly>
  );
}
