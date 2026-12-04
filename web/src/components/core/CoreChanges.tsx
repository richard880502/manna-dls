import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { CoreChanges as Changes } from "../../api/types";
import { useDocumentTitle } from "../../lib/useDocumentTitle";
import { shortDate } from "../../lib/time";
import { ErrorText, Loading } from "../common";
import { BeforeAfter } from "./BeforeAfter";

/** 看其他改動: every question whose answer changed, before / after, new text in purple. */
export function CoreChanges({ unitId }: { unitId: number }) {
  useDocumentTitle("單元想法的改動");
  const [changes, setChanges] = useState<Changes | null>(null);
  const [error, setError] = useState<string | null>(null);
  const from = useSearchParams()[0].get("from") ?? undefined;

  useEffect(() => {
    let alive = true;
    api
      .getCoreChanges(unitId, from === "home" ? from : undefined)
      .then((c) => alive && setChanges(c))
      .catch((err: unknown) => alive && setError(errorMessage(err)));
    return () => {
      alive = false;
    };
  }, [unitId, from]);

  if (error)
    return (
      <>
        <p className="crumbs">
          <Link to={`/units/${unitId}/core`}>回到單元想法</Link>
        </p>
        <ErrorText message={error} />
      </>
    );
  if (!changes) return <Loading />;
  return (
    <section aria-labelledby="changes-heading">
      <p className="crumbs">
        <Link to={`/units/${unitId}/core`}>回到單元想法</Link>
      </p>
      <div className="page-head">
        <h1 id="changes-heading">教之前與下次再教</h1>
        {changes.headline && <p className="growth-headline">「{changes.headline}」</p>}
      </div>
      {changes.cells.length === 0 && <p className="quiet-note">這次修訂沒有改動任何一題。</p>}
      {changes.cells.map((c) => (
        <article key={`${c.focus_id}:${c.question_id}`} className="changes-cell">
          <h2 className="changes-question">
            <span className="core-qid-inline">{c.question_id}</span> {c.prompt}
            {c.big_idea.trim() && <small className="quiet-note">　{c.big_idea}</small>}
          </h2>
          {c.link && (
            <p className="growth-origin">
              <span className="growth-origin-tag">⚠️ 課堂紀錄 {shortDate(c.link.run_date)}</span>
              <span>這個想法來自你上課時的標記</span>
              <Link to={`/runs/${c.link.run_id}/review`}>回到當時課堂 →</Link>
            </p>
          )}
          <BeforeAfter before={c.before} after={c.after_segments} />
        </article>
      ))}
    </section>
  );
}
