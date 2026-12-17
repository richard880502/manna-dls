import { useCallback, useId, useRef, useState, type FormEvent } from "react";
import { Link, useNavigate } from "react-router";
import { api, errorMessage } from "../../api/client";
import type { ClassDetail, Unit } from "../../api/types";
import { ErrorText, Loading, Notice } from "../common";
import { Dialog, DialogCancel } from "../Dialog";
import { usedByText } from "../../lib/classes";
import { MetaList } from "../MetaList";
import { ClassUnitRow } from "./ClassUnitRow";

/**
 * 這班的單元 (班級頁): the class's units in order, with this class's progress and note, and the two
 * ways to add one (新增單元, 從備課庫加入單元). The class itself stays with the page (#396), which
 * passes it in and gets back what a change returns.
 */
export function ClassUnits({
  classId,
  detail,
  setDetail,
  archived,
}: {
  classId: number;
  detail: ClassDetail;
  setDetail: (detail: ClassDetail) => void;
  archived: boolean;
}) {
  const navigate = useNavigate();
  const ids = useId();
  const [busy, setBusy] = useState(false);
  const [unitsError, setUnitsError] = useState<string | null>(null);
  const [unitsNotice, setUnitsNotice] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  const [library, setLibrary] = useState<Unit[] | null>(null);
  const [creating, setCreating] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const [createError, setCreateError] = useState<string | null>(null);
  /** The button 新增單元 / 從備課庫加入單元 was pressed on: focus goes back there. */
  const opener = useRef<HTMLElement | null>(null);
  const backToOpener = useCallback(() => opener.current, []);

  /** Runs a change to the class's units and shows the returned detail. */
  async function changeUnits(change: () => Promise<ClassDetail>, notice?: string): Promise<string | null> {
    setBusy(true);
    setUnitsError(null);
    setUnitsNotice(null);
    try {
      setDetail(await change());
      if (notice) setUnitsNotice(notice);
      return null;
    } catch (err) {
      const message = errorMessage(err);
      setUnitsError(message);
      return message;
    } finally {
      setBusy(false);
    }
  }

  function move(from: number, to: number) {
    if (!detail) return;
    const order = detail.units.map((u) => u.unit.id);
    const [moved] = order.splice(from, 1);
    if (moved === undefined) return;
    order.splice(to, 0, moved);
    void changeUnits(() => api.reorderClassUnits(classId, order));
  }

  function openPicker(from: HTMLElement) {
    opener.current = from;
    setPicking(true);
    setCreating(false);
    if (library) return;
    api
      .listUnits()
      .then(setLibrary)
      .catch((err: unknown) => setUnitsError(errorMessage(err)));
  }

  async function createUnit(event: FormEvent) {
    event.preventDefault();
    const title = newTitle.trim();
    if (!title) {
      setCreateError("請輸入單元名稱。");
      return;
    }
    setBusy(true);
    setCreateError(null);
    try {
      // In the library and assigned to this class in one step.
      const unit = await api.createUnit({ title, class_id: classId });
      navigate(`/units/${unit.id}`);
    } catch (err) {
      setCreateError(errorMessage(err));
      setBusy(false);
    }
  }

  const assigned = new Set(detail.units.map((u) => u.unit.id));
  const available = (library ?? []).filter((u) => !assigned.has(u.id));

  return (
    <section className="section" aria-labelledby="class-units-heading">
      <div className="head-row">
        <h2 id="class-units-heading">這班的單元</h2>
        {!archived && (
          <span className="actions">
            <button
              type="button"
              className="text-link is-plain"
              aria-haspopup="dialog"
              onClick={(event) => {
                opener.current = event.currentTarget;
                setNewTitle("");
                setCreateError(null);
                setCreating(true);
                setPicking(false);
              }}
            >
              新增單元
            </button>
            <button
              type="button"
              className="text-link"
              aria-haspopup="dialog"
              onClick={(event) => openPicker(event.currentTarget)}
            >
              從備課庫加入單元
            </button>
          </span>
        )}
      </div>

      {picking && (
        <Dialog title="從備課庫加入單元" returnFocus={backToOpener} onClose={() => setPicking(false)} busy={busy}>
          <p className="field-hint">
            已做好的學習單：先把單元加入班級，再按那一列的「加學習單」。{" "}
            <Link className="text-link is-plain" to="/units">
              看所有單元
            </Link>
          </p>
          {!library ? (
            <Loading />
          ) : available.length === 0 ? (
            <p className="empty-line">
              {library.length === 0 ? "備課庫還沒有單元。" : "備課庫的單元都已經加入這個班級。"}
            </p>
          ) : (
            <ul className="rows is-compact">
              {available.map((u) => (
                <li key={u.id} className="row">
                  <div>
                    <strong>{u.title}</strong>
                    <MetaList className="meta" items={[`${u.lesson_count} 節課例`, usedByText(u.classes)]} />
                  </div>
                  <p className="side">
                    <button
                      type="button"
                      className="secondary-button small-button"
                      aria-label={`把「${u.title}」加入這個班級`}
                      disabled={busy}
                      onClick={() => void changeUnits(() => api.assignUnit(classId, u.id), `已加入「${u.title}」。`)}
                    >
                      加入
                    </button>
                  </p>
                </li>
              ))}
            </ul>
          )}
        </Dialog>
      )}

      {creating && (
        <Dialog
          title="新增單元"
          returnFocus={backToOpener}
          onClose={() => setCreating(false)}
          busy={busy}
          dirty={newTitle.trim() !== ""}
        >
          <form onSubmit={createUnit} aria-label="新增單元">
            <label className="field-label" htmlFor={`${ids}-new-unit`}>
              新單元名稱
            </label>
            <input
              id={`${ids}-new-unit`}
              value={newTitle}
              placeholder="例如：龍騰 B1 L3 Not only… but also 倒裝句"
              disabled={busy}
              onChange={(e) => setNewTitle(e.target.value)}
            />
            <p className="field-hint">新單元會放進備課庫，並由這個班級取用；之後也可以給其他班級用。</p>
            <ErrorText message={createError} />
            <div className="button-row">
              <button type="submit" className="primary-button" disabled={busy}>
                {busy ? "建立中…" : "建立並加入這個班級"}
              </button>
              <DialogCancel disabled={busy} />
            </div>
          </form>
        </Dialog>
      )}

      {detail.units.length === 0 ? (
        <p className="empty-line">這個班級還沒有單元（單元是一個教學主題，可以給好幾個班用）。從備課庫加入，或新增一個單元；已做好的學習單，放進單元的課例後就能用在這個班。</p>
      ) : (
        <ol className="rows">
          {detail.units.map((item, i) => (
            <ClassUnitRow
              key={item.unit.id}
              item={item}
              index={i}
              total={detail.units.length}
              busy={busy}
              onMove={move}
              onRemove={(unit) =>
                void changeUnits(
                  () => api.unassignUnit(classId, unit.id),
                  `已把「${unit.title}」移出這個班級。單元還在備課庫，這班上過的紀錄也都保留。`,
                )
              }
              onNote={(unitId, note) => changeUnits(() => api.updateClassUnit(classId, unitId, note))}
            />
          ))}
        </ol>
      )}
      {unitsNotice && <Notice tone="success">{unitsNotice}</Notice>}
      <ErrorText message={unitsError} />
    </section>
  );
}
