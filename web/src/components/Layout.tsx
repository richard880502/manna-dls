import { useMediaQuery } from "../lib/useMediaQuery";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Outlet, useLocation, useOutletContext } from "react-router";
import { api } from "../api/client";
import { useApp } from "../context/AppContext";
import { PREP_SESSIONS_CHANGED } from "../lib/prep";
import { RouteTitle } from "../lib/routeTitle";
import { useLoad } from "../lib/useLoad";
import { loadSidebarPreference, NAV_COUNTS_PREFIX, readJson, saveSidebarCollapsed, writeJson } from "../lib/storage";
import { usePendingUploads } from "../lib/usePendingUploads";
import { DemoBanner, Loading } from "./common";
import { ResumeRun } from "./record/ResumeRun";
import { Sidebar } from "./shell/Sidebar";
import { TopBar } from "./shell/TopBar";
import { WorksheetNotices } from "./shell/WorksheetNotices";
import type { Home } from "../api/types";
import type { HomeLoad } from "./shell/useShellHome";

const SIDEBAR_ID = "shell-sidebar";

const RUN_CONSOLE_PATH = /^\/runs\/\d+\/?$/;

/** Working pages with two columns get the wider frame; the in-class console a narrower one. */
function frameClass(pathname: string): string {
  if (RUN_CONSOLE_PATH.test(pathname)) return " is-console";
  if (/^\/(lessons\/\d+|units\/\d+\/core|runs\/\d+\/review|admin|draft-reviews(?:\/|$)|worksheets\/\d+)/.test(pathname)) return " is-wide";
  // 個人設定's 備課偏好 tab: P2–P5 beside the habits on a wide screen (#284).
  if (pathname === "/settings/preferences") return " is-wide";
  // 我的備課 (cards or a list): the one page whose cards need a wider frame than the list pages.
  if (pathname === "/prep") return " is-gallery";
  // 資源 (平台教材, 我的教材, 學習單範本): a grid of cards, three across on a wide screen; 知識庫 a
  // wall of smaller ones, four or five across.
  if (["/reference", "/materials", "/templates", "/knowledge"].includes(pathname)) return " is-wide";
  if (pathname === "/") return " is-home";
  if (pathname.startsWith("/create/")) return " is-create";
  if (/^\/prep\/\d+/.test(pathname)) return " is-prep";
  return "";
}

type Nav = Home["nav"];

const navCountsKey = (teacherId: number) => `${NAV_COUNTS_PREFIX}${teacherId}`;

/** The sidebar counts this tab last saw for the teacher; null when none, or when the stored value is not counts. */
function readNavCounts(teacherId: number): Nav | null {
  const value = readJson(navCountsKey(teacherId), "session") as Partial<Nav> | null;
  return value && [value.prep_count, value.run_count, value.reflections_pending].every((n) => typeof n === "number")
    ? (value as Nav)
    : null;
}

/** Below 80rem the prep page's two panes (worksheet | conversation) are too tight beside the full sidebar. */
const COMPACT_QUERY = "(max-width: 79.9375rem)";
const PREP_SESSION_PATH = /^\/prep\/\d+\/?$/;

/** The sidebar's default on the prep page of a laptop-sized window; her own stored choice always wins over it. */
export function autoCollapsesSidebar(pathname: string, compact: boolean): boolean {
  return compact && PREP_SESSION_PATH.test(pathname);
}

interface ShellContext {
  topSlot: HTMLElement | null;
  home: HomeLoad;
}

/** From this width the sidebar is a column beside the page and the greeting sits in the top bar. */
const WIDE_QUERY = "(min-width: 56.25rem)";

/**
 * Lets a page take over the top bar: what it renders here replaces the navigation (the in-class
 * console shows 「上課中」 and 「結束本節課」, and the sidebar and the menu button step aside, so
 * nothing invites a stray tap during class). Outside the shell, for example in a page rendered on
 * its own, the content stays in the page.
 */
export function TopBarSlot({ children }: { children: ReactNode }) {
  const context = useOutletContext<ShellContext | null>();
  if (context == null) return <div className="top-slot-inline">{children}</div>;
  return context.topSlot ? createPortal(children, context.topSlot) : null;
}

/**
 * A new page starts at the top; an address with #anchor scrolls
 * to that section, and keeps it in view while the page above it is still loading, until the
 * teacher scrolls herself.
 */
function useScrollOnNavigate(pathname: string, hash: string) {
  useEffect(() => {
    let id = hash.slice(1);
    try {
      id = decodeURIComponent(id);
    } catch {
      // A pasted fragment may include a literal %. Keep the page usable.
    }
    if (!id) {
      try {
        window.scrollTo({ top: 0 });
      } catch {
        // jsdom / old browsers
      }
      return undefined;
    }
    let stopped = false;
    const go = () => {
      if (!stopped) document.getElementById(id)?.scrollIntoView?.({ block: "start" });
    };
    const observer = typeof ResizeObserver === "function" ? new ResizeObserver(go) : null;
    const stop = () => {
      stopped = true;
      observer?.disconnect();
      window.clearTimeout(timer);
      for (const type of ["wheel", "touchstart", "keydown"] as const) window.removeEventListener(type, stop);
    };
    const timer = window.setTimeout(stop, 2000);
    for (const type of ["wheel", "touchstart", "keydown"] as const) window.addEventListener(type, stop, { passive: true });
    observer?.observe(document.body);
    go();
    return stop;
  }, [pathname, hash]);
}

/**
 * The app shell: a left sidebar (wide screens: 248px, foldable to icons; narrow screens: a drawer
 * opened from ☰ in the top bar), the top bar, and the page beside it. Every signed-in page renders here.
 */
export function Layout() {
  const { preferencesStatus, teacher } = useApp();
  const location = useLocation();
  const { pathname, hash } = location;
  // The sidebar's counts and the home page read the same /api/home; it is read again on every
  // page change, so the counts follow what she just did.
  const homeLoad = useLoad(api.home, pathname, { keepPrevious: true });
  const home: HomeLoad = { data: homeLoad.data, error: homeLoad.error, reload: homeLoad.reload };
  const nav = homeLoad.data?.nav;
  const teacherId = teacher?.id ?? null;
  // The counts beside 我的備課 and 課堂紀錄 are remembered for this tab, so a reload shows them at once.
  const remembered = useMemo(() => (teacherId === null ? null : readNavCounts(teacherId)), [teacherId]);
  useEffect(() => {
    if (nav && teacherId !== null) writeJson(navCountsKey(teacherId), nav, "session");
  }, [nav, teacherId]);
  const wide = useMediaQuery(WIDE_QUERY);
  const reloadHome = homeLoad.reload;
  // A conversation was deleted or renamed: 備課's count moves with it.
  useEffect(() => {
    window.addEventListener(PREP_SESSIONS_CHANGED, reloadHome);
    return () => window.removeEventListener(PREP_SESSIONS_CHANGED, reloadHome);
  }, [reloadHome]);
  const [topSlot, setTopSlot] = useState<HTMLElement | null>(null);
  // Her own choice (stored): null until she has used the toggle. The automatic fold on the prep page is
  // derived at render (no flash, nothing stored), so it never turns into her preference.
  const [preference, setPreference] = useState(loadSidebarPreference);
  const compact = useMediaQuery(COMPACT_QUERY);
  const collapsed = preference ?? autoCollapsesSidebar(pathname, compact);
  // The drawer belongs to the location it was opened at: any navigation closes it.
  const [drawerAt, setDrawerAt] = useState<string | null>(null);
  const drawerOpen = drawerAt === location.key && !wide;
  // Clear the old history entry too, so Back or resizing cannot reopen the drawer.
  if (drawerAt !== null && !drawerOpen) setDrawerAt(null);
  const menuRef = useRef<HTMLButtonElement>(null);
  const sideRef = useRef<HTMLDivElement>(null);

  useScrollOnNavigate(pathname, hash);
  usePendingUploads(pathname);

  // Let Tab leave the drawer, then uncover the newly focused control.
  useEffect(() => {
    if (!drawerOpen) return undefined;
    sideRef.current?.querySelector<HTMLElement>("a[href]")?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      setDrawerAt(null);
      menuRef.current?.focus();
    };
    const onPointer = (event: Event) => {
      const target = event.target instanceof Node ? event.target : null;
      if (target && (sideRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      setDrawerAt(null);
    };
    const onFocus = (event: FocusEvent) => {
      if (event.target instanceof Node && !sideRef.current?.contains(event.target)) setDrawerAt(null);
    };
    // An immediate Back may arrive before the router commits the new screen.
    const onHistory = () => setDrawerAt(null);
    window.addEventListener("popstate", onHistory);
    document.addEventListener("focusin", onFocus);
    document.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("touchstart", onPointer);
    return () => {
      window.removeEventListener("popstate", onHistory);
      document.removeEventListener("focusin", onFocus);
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("touchstart", onPointer);
    };
  }, [drawerOpen]);

  const toggleCollapsed = () => {
    saveSidebarCollapsed(!collapsed);
    setPreference(!collapsed);
  };

  return (
    <>
      <a
        className="skip-link"
        href="#main-content"
        onClick={(event) => {
          // Move focus without leaving "#main-content" in the address.
          event.preventDefault();
          const main = document.getElementById("main-content");
          main?.focus();
          main?.scrollIntoView?.({ block: "start" });
        }}
      >
        跳到主要內容
      </a>
      <DemoBanner />
      {/* Not on the in-class console: nothing there may invite a stray tap. */}
      <WorksheetNotices hidden={RUN_CONSOLE_PATH.test(pathname)} />
      <div className={`shell${collapsed ? " is-collapsed" : ""}${drawerOpen ? " is-drawer-open" : ""}`}>
        <Sidebar
          id={SIDEBAR_ID}
          ref={sideRef}
          collapsed={collapsed}
          nav={nav ?? remembered}
          onToggleCollapsed={toggleCollapsed}
          onCloseDrawer={() => {
            setDrawerAt(null);
            menuRef.current?.focus();
          }}
        />
        <div className="side-scrim" aria-hidden="true" />

        <div className="shell-main">
          <TopBar
            frame={frameClass(pathname)}
            menuRef={menuRef}
            sidebarId={SIDEBAR_ID}
            drawerOpen={drawerOpen}
            onToggleDrawer={() => setDrawerAt(drawerOpen ? null : location.key)}
            slotRef={setTopSlot}
            greeting={wide && pathname === "/"}
          />

          <main id="main-content" tabIndex={-1} className={`workspace${frameClass(pathname)}`}>
            <ResumeRun />
            {/* The class console needs no preferences, and a weak network must not hold it back. */}
            {preferencesStatus === "loading" && !RUN_CONSOLE_PATH.test(pathname) ? (
              <>
                {/* The tab already carries the page's name; the page itself shows the same skeleton once it opens. */}
                <RouteTitle pathname={pathname} search={location.search} />
                <Loading />
              </>
            ) : (
              <Outlet context={{ topSlot, home } satisfies ShellContext} />
            )}
          </main>
        </div>
      </div>
    </>
  );
}
