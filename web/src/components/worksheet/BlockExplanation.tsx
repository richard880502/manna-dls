import { useEffect, useId, useRef, useState } from "react";
import { api } from "../../api/client";
import { useLoad } from "../../lib/useLoad";
import { ErrorText, Loading } from "../common";
import { SharedRecords } from "../community/SharedRecords";
import type { WorksheetController } from "./useWorksheet";

/** The wait before 「opened」 is sent a second time. */
const RETRY_MS = 5_000;

/**
 * 「打開原作者的說明」 beside an adopted block: what the first author shared about it. For the
 * teacher only: not printed and never part of the worksheet, and gone once the author withdraws it.
 */
export function BlockExplanation({ ws, blockId, name }: { ws: WorksheetController; blockId: string; name: string }) {
  const here = ws.state?.explanations?.find((e) => e.block_id === blockId);
  if (!ws.state || !here) return null;
  return <Explanation key={ws.state.id} worksheetId={ws.state.id} blockId={blockId} own={here.own} name={name} />;
}

function Explanation({
  worksheetId,
  blockId,
  own: listedOwn,
  name,
}: {
  worksheetId: number;
  blockId: string;
  own: boolean;
  name: string;
}) {
  const bodyId = useId();
  const [open, setOpen] = useState(false);
  const [wanted, setWanted] = useState(false);
  const { data, error, reload } = useLoad(() => api.community.explanation(worksheetId, blockId), undefined, {
    enabled: wanted,
  });
  const own = data?.own ?? listedOwn;

  // The research asks whether she saw the author's words, so it is sent once they are on the page.
  const shown = open && data !== null && data.own;
  const report = useRef<"due" | "sending" | "done">("due");
  useEffect(() => {
    if (!shown || report.current !== "due") return;
    report.current = "sending";
    const send = async () => {
      await api.community.explanationOpened(worksheetId, blockId);
      report.current = "done";
    };
    // It goes on when she folds the text or leaves: she did see it. After two failures it waits
    // for the next opening, and she is not told.
    send().catch(() => {
      setTimeout(() => {
        send().catch(() => {
          report.current = "due";
        });
      }, RETRY_MS);
    });
  }, [shown, worksheetId, blockId]);

  function toggle() {
    if (!open) {
      setWanted(true);
      if (error !== null) reload();
    }
    setOpen(!open);
  }

  const what = own ? "原作者的說明" : "原作者分享的紀錄";
  const label = open ? `收合${what}` : own ? `打開${what}` : `看${what}`;
  return (
    <div className="ws-explanation" lang="zh-Hant">
      <button
        type="button"
        className="text-link"
        aria-expanded={open}
        aria-controls={bodyId}
        aria-label={`${label} ${name}`}
        onClick={toggle}
      >
        {label}
      </button>
      <div id={bodyId} role="group" aria-label={what} hidden={!open}>
        {data ? <SharedRecords items={data.items} /> : error !== null ? <ErrorText message={error} /> : open && <Loading label="讀取中…" />}
      </div>
    </div>
  );
}
