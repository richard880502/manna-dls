import { isTool, TIERED_NAME, TOOL_NAME } from "./create";
import { useDocumentTitle } from "./useDocumentTitle";

/** One entry per route: the generic name its page uses as the tab title before it knows more (a lesson's name, a unit's title). */
const ROUTES: ReadonlyArray<readonly [RegExp, string]> = [
  [/^\/$/, "首頁"],
  [/^\/prep$/, "我的備課"],
  [/^\/prep\/[^/]+$/, "備課對話"],
  [/^\/classes$/, "班級"],
  [/^\/classes\/[^/]+$/, "班級"],
  [/^\/units$/, "備課庫"],
  [/^\/units\/[^/]+$/, "單元"],
  [/^\/units\/[^/]+\/core$/, "單元想法"],
  [/^\/lessons\/[^/]+$/, "課例"],
  [/^\/runs\/[^/]+$/, "上課"],
  [/^\/runs\/[^/]+\/review$/, "課後補寫"],
  [/^\/settings$/, "個人設定"],
  [/^\/settings\/preferences$/, "我的備課偏好"],
  [/^\/community$/, "社群分享"],
  [/^\/community\/teachers\/[^/]+$/, "名片"],
  [/^\/materials$/, "我的教材"],
  [/^\/templates$/, "學習單範本"],
  [/^\/templates\/[^/]+$/, "版型"],
  [/^\/reference$/, "平台教材"],
  [/^\/draft-reviews(?:\/[^/]+)?$/, "我的初稿檢核"],
  [/^\/worksheets\/[^/]+$/, "學習單"],
  [/^\/knowledge$/, "知識庫"],
  [/^\/admin$/, "後台管理"],
  [/^\/admin\/library$/, "教材與範本管理"],
  [/^\/welcome$/, "歡迎"],
];

/**
 * The generic tab name of the page at this address, for the moments before the page itself is
 * mounted (checking the sign-in, loading her preferences); null for an address with no page.
 */
export function routeTitle(pathname: string, search = ""): string | null {
  const path = pathname.length > 1 ? pathname.replace(/\/+$/, "") : pathname;
  if (path === "/record") return new URLSearchParams(search).get("show") === "reflection" ? "課程反思" : "課堂紀錄";
  const tool = /^\/create\/([^/]+)$/.exec(path)?.[1];
  if (tool === "tiered") return TIERED_NAME;
  if (tool !== undefined) return isTool(tool) ? TOOL_NAME[tool] : null;
  return ROUTES.find(([pattern]) => pattern.test(path))?.[1] ?? null;
}

/**
 * Names the tab after the page that is about to open. Render it only in place of the page (the
 * loading gates), never around it: a parent's effect runs after its children's and would
 * overwrite the page's own title.
 */
export function RouteTitle({ pathname, search }: { pathname: string; search: string }) {
  useDocumentTitle(routeTitle(pathname, search));
  return null;
}
