import { Navigate, useLocation, useParams } from "react-router";
import { isTool } from "../lib/create";
import type { HomeRestore } from "../lib/longMaterial";
import { isChatTool } from "../lib/start";

/**
 * /start/:tool is only a redirect now (#321): the questions live in the home page's chat window, so
 * a home tile, or 幫我檢核初稿 from the ＋新增備課 menu (#567), goes back to / with its tool in the
 * router state (an incoming restore passes through). A tool that is not a chat tool still has its own
 * page (/create/:tool), so it goes there instead.
 */
export function StartPage() {
  const { tool } = useParams();
  const location = useLocation();
  // The retired generator: its page says what to do instead (#632).
  if (tool === "tiered") return <Navigate to="/create/tiered" replace />;
  if (!isChatTool(tool)) {
    return isTool(tool) ? <Navigate to={`/create/${tool}`} replace /> : <Navigate to="/" replace />;
  }
  const state = location.state;
  const incoming = state && typeof state === "object" ? (state as HomeRestore) : {};
  return <Navigate to="/" replace state={{ ...incoming, startTool: tool }} />;
}
