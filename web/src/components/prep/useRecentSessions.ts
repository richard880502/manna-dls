import { useEffect } from "react";
import { api } from "../../api/client";
import { PREP_SESSIONS_CHANGED } from "../../lib/prep";
import { useLoad } from "../../lib/useLoad";

/** Share one list between the sidebar and the homepage. */
export function useRecentSessions(pathname: string) {
  const key = pathname === "/" || pathname.startsWith("/prep") ? pathname : "elsewhere";
  const { data, reload } = useLoad(api.listPrepSessions, key, { optional: true, keepPrevious: true });
  useEffect(() => {
    window.addEventListener(PREP_SESSIONS_CHANGED, reload);
    return () => window.removeEventListener(PREP_SESSIONS_CHANGED, reload);
  }, [reload]);
  return data?.sessions ?? null;
}
