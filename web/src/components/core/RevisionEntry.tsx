import { useEffect, useState } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";
import { REVISION_HINT } from "../../lib/coreRevision";

/** On the unit's CoRe page once the pre-teaching version is done: the way into 修訂單元想法. */
export function RevisionEntry({ unitId }: { unitId: number }) {
  const [status, setStatus] = useState<"none" | "draft" | "completed" | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .getCoreRevision(unitId)
      .then((r) => alive && setStatus(r.status))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [unitId]);
  if (!status) return null;
  const label = status === "draft" ? "繼續修訂單元想法" : status === "completed" ? "再修訂一次" : "教完了，修訂單元想法";
  return (
    <aside className="revision-entry" aria-label="教完後修訂">
      <div>
        <p className="revision-entry-title">教完這個單元之後</p>
        <p className="quiet-note">{REVISION_HINT}教之前寫的會留著，修訂另存成新的一份。</p>
      </div>
      <div className="button-row">
        <Link className="primary-button" to={`/units/${unitId}/core?revise=1`}>
          {label}
        </Link>
        {status === "completed" && <Link to={`/units/${unitId}/core?changes=1`}>看上次的改動</Link>}
      </div>
    </aside>
  );
}
