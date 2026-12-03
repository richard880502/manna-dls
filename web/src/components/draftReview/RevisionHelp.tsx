import { useEffect, useId, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import { ErrorText } from "../common";

export function RevisionHelp({ reviewId, version, checkId, itemId, onManna, onManualEdit }: {
  reviewId: number;
  version: number;
  checkId: number;
  itemId: string;
  onManna: (trigger: HTMLElement | null) => void;
  onManualEdit?: () => void;
}) {
  const id = useId();
  const [direction, setDirection] = useState<string | null>(null);
  const [shown, setShown] = useState(false);
  const [busy, setBusy] = useState<"direction" | "manna" | null>(null);
  const [error, setError] = useState("");
  const live = useRef(false);
  const mannaButton = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    live.current = true;
    return () => { live.current = false; };
  }, []);

  async function choose(mode: "direction" | "manna") {
    setBusy(mode);
    setError("");
    try {
      const result = await api.draftReviews.revisionHelp(reviewId, version, checkId, itemId, mode);
      if (!live.current) return;
      if (mode === "direction") {
        setDirection(result.direction);
        setShown(true);
      } else {
        onManna(mannaButton.current);
      }
    } catch (err) {
      if (live.current) setError(errorMessage(err));
    } finally {
      if (live.current) setBusy(null);
    }
  }

  return (
    <div className="draft-revision-help">
      <div className="button-row">
        <button type="button" className="secondary-button small-button" aria-expanded={shown} aria-controls={id}
          aria-disabled={busy !== null} onClick={() => {
            if (busy) return;
            if (direction) setShown(!shown);
            else void choose("direction");
          }}>
          {busy === "direction" ? "讀取修改方向…" : shown ? "收起修改方向" : "看修改方向"}
        </button>
        <button ref={mannaButton} type="button" className="secondary-button small-button" aria-disabled={busy !== null}
          onClick={() => { if (!busy) void choose("manna"); }}>
          請 Manna 幫我改
        </button>
        {onManualEdit && (
          <button type="button" className="text-link is-plain" onClick={onManualEdit}>前往初稿編輯</button>
        )}
      </div>
      <div id={id} role="status" hidden={!shown}>{direction}</div>
      <ErrorText message={error} />
    </div>
  );
}
