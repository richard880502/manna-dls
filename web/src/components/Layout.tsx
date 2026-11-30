import { useRecentSessions } from "./prep/useRecentSessions";
import type { PrepSessionSummary } from "../api/types";
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Link, Outlet, useLocation, useOutletContext } from "react-router";
import { useApp } from "../context/AppContext";
import { loadSidebarPreference, saveSidebarCollapsed } from "../lib/storage";
import { DemoBanner, Loading } from "./common";
import { Icon } from "./Icon";
import { Sidebar } from "./shell/Sidebar";

const SIDEBAR_ID = "shell-sidebar";

/** Working pages with two columns get the wider frame; the in-class console a narrower one. */
function frameClass(pathname: string): string {
  if (/^\/runs\/\d+\/?$/.test(pathname)) return " is-console";
  if (/^\/(lessons\/\d+|units\/\d+\/core|runs\/\d+\/review|admin|draft-reviews(?:\/|$)|worksheets\/\d+)/.test(pathname)) return " is-wide";
  if (pathname === "/preferences") return " is-narrow";
  // 我的作品 (cards or a list): the one page whose cards need a wider frame than the list pages.
  if (pathname === "/prep") return " is-gallery";
  // 資源 (平台教材, 我的教材, 學習單範本): a grid of cards, three across on a wide screen; 知識庫 a
  // wall of smaller ones, four or five across.
  if (["/reference", "/materials", "/templates", "/knowledge"].includes(pathname)) return " is-wide";
  if (pathname === "/") return " is-home";
  if (pathname.startsWith("/create/")) return " is-create";
  if (/^\/prep\/\d+/.test(pathname)) return " is-prep";
  return "";
}

/** Below 80rem the prep page's two panes (worksheet | conversation) are too tight beside the full sidebar. */
const COMPACT_QUERY = "(max-width: 79.9375rem)";
const PREP_SESSION_PATH = /^\/prep\/\d+\/?$/;

/** The sidebar's default on the prep page of a laptop-sized window; her own stored choice always wins over it. */
export function autoCollapsesSidebar(pathname: string, compact: boolean): boolean {
  return compact && PREP_SESSION_PATH.test(pathname);
}

function subscribeCompact(onChange: () => void): () => void {
  if (typeof window.matchMedia !== "function") return () => {};
  const query = window.matchMedia(COMPACT_QUERY);
  query.addEventListener?.("change", onChange);
  return () => query.removeEventListener?.("change", onChange);
}

function isCompact(): boolean {
  try {
    return typeof window.matchMedia === "function" && window.matchMedia(COMPACT_QUERY).matches;
  } catch {
    return false;
  }
}

interface ShellContext {
  topSlot: HTMLElement | null;
  recentSessions: PrepSessionSummary[] | null;
}

export function useShellRecentSessions() {
  return useOutletContext<ShellContext | null>()?.recentSessions ?? null;
}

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
    const id = decodeURIComponent(hash.replace(/^#/, ""));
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
 * opened from ☰ in the top bar) and the page beside it. Every signed-in page renders here.
 */
export function Layout() {
  const { preferencesStatus } = useApp();
  const location = useLocation();
  const { pathname, hash } = location;
  const recentSessions = useRecentSessions(pathname);
  const [topSlot, setTopSlot] = useState<HTMLElement | null>(null);
  // Her own choice (stored): null until she has used the toggle. The automatic fold on the prep page is
  // derived at render (no flash, nothing stored), so it never turns into her preference.
  const [preference, setPreference] = useState(loadSidebarPreference);
  const compact = useSyncExternalStore(subscribeCompact, isCompact, () => false);
  const collapsed = preference ?? autoCollapsesSidebar(pathname, compact);
  // The drawer belongs to the location it was opened at: any navigation closes it.
  const [drawerAt, setDrawerAt] = useState<string | null>(null);
  const drawerOpen = drawerAt === location.key;
  const menuRef = useRef<HTMLButtonElement>(null);
  const sideRef = useRef<HTMLDivElement>(null);

  useScrollOnNavigate(pathname, hash);

  // The open drawer: Escape or a tap outside closes it. It does not hold focus in.
  useEffect(() => {
    if (!drawerOpen) return undefined;
    sideRef.current?.querySelector<HTMLElement>("a[href]")?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setDrawerAt(null);
      menuRef.current?.focus();
    };
    const onPointer = (event: Event) => {
      const target = event.target instanceof Node ? event.target : null;
      if (target && (sideRef.current?.contains(target) || menuRef.current?.contains(target))) return;
      setDrawerAt(null);
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("touchstart", onPointer);
    return () => {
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
      <div className={`shell${collapsed ? " is-collapsed" : ""}${drawerOpen ? " is-drawer-open" : ""}`}>
        <Sidebar
          id={SIDEBAR_ID}
          ref={sideRef}
          collapsed={collapsed}
          sessions={recentSessions}
          onToggleCollapsed={toggleCollapsed}
          onCloseDrawer={() => {
            setDrawerAt(null);
            menuRef.current?.focus();
          }}
        />
        <div className="side-scrim" aria-hidden="true" />

        <div className="shell-main">
          <header className="shell-top">
            <button
              ref={menuRef}
              type="button"
              className="side-icon-button shell-menu"
              aria-label="選單"
              aria-expanded={drawerOpen}
              aria-controls={SIDEBAR_ID}
              onClick={() => setDrawerAt(drawerOpen ? null : location.key)}
            >
              <Icon name="menu" />
            </button>
            <Link className="brand" to="/" aria-label="Manna 首頁">
              <span className="star" aria-hidden="true" />
              Manna
            </Link>
            <div className="top-slot" ref={setTopSlot} />
          </header>

          <main id="main-content" tabIndex={-1} className={`workspace${frameClass(pathname)}`}>
            {preferencesStatus === "loading" ? (
              <Loading label="正在載入你的備課偏好…" />
            ) : (
              <Outlet context={{ topSlot, recentSessions } satisfies ShellContext} />
            )}
          </main>
        </div>
      </div>
    </>
  );
}
