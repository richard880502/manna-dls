import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router";
import { api, errorMessage } from "../api/client";
import { ErrorText, Loading } from "../components/common";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import type { SheetToShow } from "../lib/prep";

/**
 * `/worksheets/:worksheetId` (#345): a worksheet is edited beside its conversation, so its old
 * address opens that conversation (made the first time; someone else's worksheet stays 找不到 and
 * nothing is made) and replaces itself in the history with it, so Back does not come here again.
 * The conversation is told which worksheet to show and, from 初稿檢核, which block (`SheetToShow`).
 */
export function WorksheetOpenPage() {
  useDocumentTitle("學習單");

  const raw = useParams<{ worksheetId: string }>().worksheetId;
  const id = Number(raw);

  // Not a positive integer → invalid link
  if (!Number.isInteger(id) || id <= 0) {
    return (
      <>
        <ErrorText message="找不到這份學習單。" />
        <p className="after-rows">
          <Link to="/prep">回我的作品</Link>
        </p>
      </>
    );
  }

  // Key by id so a new worksheetId remounts the child with fresh state
  return <OpenWorksheet key={id} id={id} />;
}

function OpenWorksheet({ id }: { id: number }) {
  const navigate = useNavigate();
  const location = useLocation();

  // Read draftBlock from incoming navigation state; keep only if it is a string
  const draftBlock =
    (location.state as { draftBlock?: unknown } | null)?.draftBlock;
  const safeDraft = typeof draftBlock === "string" ? draftBlock : undefined;

  // null while asking; the conversation page replaces this one when the answer comes.
  const [errMsg, setErrMsg] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let alive = true;

    api
      .openWorksheetPrepSession(id)
      .then((opened) => {
        if (!alive) return;
        const state: SheetToShow = {
          worksheetId: id,
          ...(safeDraft ? { draftBlock: safeDraft } : {}),
        };
        navigate(`/prep/${opened.session_id}`, { replace: true, state });
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setErrMsg(errorMessage(err));
      });

    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- asked once per id and per 再試一次
  }, [id, attempt]);

  if (errMsg === null) return <Loading label="正在打開學習單…" />;
  return (
    <>
      <ErrorText message={errMsg} />
      <p className="after-rows">
        <button
          type="button"
          className="text-link is-plain"
          onClick={() => {
            setErrMsg(null);
            setAttempt((a) => a + 1);
          }}
        >
          再試一次
        </button>
        {"\u3000"}
        <Link to="/prep">回我的作品</Link>
      </p>
    </>
  );
}
