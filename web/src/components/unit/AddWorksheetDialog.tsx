import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { UnitLesson, WorksheetSummary } from "../../api/types";
import { ErrorText, Loading } from "../common";
import { Dialog } from "../Dialog";
import { MetaList } from "../MetaList";
import { shortDateTime } from "../../lib/time";

/**
 * 加入已做好的學習單: the teacher's made worksheets that are in no lesson yet, newest first; 加入
 * files one under the unit as a lesson of its own (no 7-step workspace), and the unit page shows it.
 */
export function AddWorksheetDialog({
  unitId,
  returnFocus,
  onClose,
  onAdded,
}: {
  unitId: number;
  returnFocus: () => HTMLElement | null;
  onClose: () => void;
  onAdded: (lesson: UnitLesson, name: string) => void;
}) {
  const [sheets, setSheets] = useState<WorksheetSummary[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    api
      .listWorksheets()
      .then((all) => {
        if (!alive.current) return;
        setSheets(
          all
            .filter((w) => w.generated && w.lesson === null)
            .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at)),
        );
      })
      .catch((err) => {
        if (!alive.current) return;
        setLoadError(errorMessage(err));
      });
    return () => {
      alive.current = false;
    };
  }, []);

  async function add(w: WorksheetSummary) {
    const name = w.title.trim() || "未命名的學習單";
    setBusy(true);
    setError(null);
    try {
      const lesson = await api.addWorksheetToUnit(unitId, w.id);
      onAdded(lesson, name);
    } catch (err) {
      // onAdded unmounts this dialog: only touch state while it is still here.
      if (alive.current) {
        setError(errorMessage(err));
        setBusy(false);
      }
    }
  }

  return (
    <Dialog title="加入已做好的學習單" returnFocus={returnFocus} onClose={onClose} busy={busy}>
      <p className="field-hint">學習單會成為這個單元的一節課例，打開就是學習單，不用再走逐步設計。</p>
      {loadError ? (
        <ErrorText message={loadError} />
      ) : sheets === null ? (
        <Loading />
      ) : sheets.length === 0 ? (
        <p className="empty-line">
          我的備課裡沒有還沒放進單元的學習單。<Link to="/prep">到我的備課</Link>
        </p>
      ) : (
        <ul className="rows is-compact">
          {sheets.map((w) => {
            const name = w.title.trim() || "未命名的學習單";
            return (
              <li key={w.id} className="row">
                <div>
                  <strong>{name}</strong>
                  <MetaList className="meta" items={[`更新於 ${shortDateTime(w.updated_at)}`]} />
                </div>
                <p className="side">
                  <button
                    type="button"
                    className="secondary-button small-button"
                    aria-label={`把「${name}」加入這個單元`}
                    disabled={busy}
                    onClick={() => void add(w)}
                  >
                    加入
                  </button>
                </p>
              </li>
            );
          })}
        </ul>
      )}
      <ErrorText message={error} />
    </Dialog>
  );
}
