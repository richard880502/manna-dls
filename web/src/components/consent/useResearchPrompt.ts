import { useState } from "react";
import { api } from "../../api/client";
import type { ResearchStatement } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { RESEARCH_ASKED_KEY, readStored, writeStored } from "../../lib/storage";
import { useLoad } from "../../lib/useLoad";

/**
 * The 研究說明 to ask her about on the home page (#710): null once she answered or put it off in
 * this tab, while nothing is published, and when the read failed. `waiting` until that is known,
 * so that another window does not open first.
 */
export function useResearchPrompt(enabled: boolean): {
  statement: ResearchStatement | null;
  waiting: boolean;
  close: () => void;
} {
  const { teacher } = useApp();
  const { data, loading } = useLoad(() => api.myResearchConsent(), undefined, { enabled, optional: true });
  const [closed, setClosed] = useState("");
  const open = data?.status === "pending" ? data.statement : null;
  const key = `${teacher?.id}:${open?.version_no}`;
  return {
    statement: open && closed !== key && readStored(RESEARCH_ASKED_KEY, "session") !== key ? open : null,
    waiting: loading,
    close: () => {
      // Kept for this tab only: a teacher who put it off is asked again on another visit.
      writeStored(RESEARCH_ASKED_KEY, key, "session");
      setClosed(key);
    },
  };
}
