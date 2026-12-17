import { shortDate } from "../../lib/time";
import { useId, useState, type FormEvent } from "react";
import { Link } from "react-router";
import type { ClassUnit, Unit } from "../../api/types";
import { ErrorText } from "../common";
import { CLASS_NOTE_MAX_CHARS } from "../../lib/classes";
import { MetaList } from "../MetaList";

/** One unit as this class uses it: a ruled row with this class's progress and note. */
export function ClassUnitRow({
  item,
  index,
  total,
  busy,
  onMove,
  onRemove,
  onNote,
}: {
  item: ClassUnit;
  index: number;
  total: number;
  busy: boolean;
  onMove: (from: number, to: number) => void;
  onRemove: (unit: Unit) => void;
  onNote: (unitId: number, note: string) => Promise<string | null>;
}) {
  const id = useId();
  const [editing, setEditing] = useState(false);
  const [more, setMore] = useState(false);
  const [draft, setDraft] = useState(item.note);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { unit } = item;

  async function saveNote(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    setError(null);
    const failed = await onNote(unit.id, draft.trim());
    setSaving(false);
    if (failed) setError(failed);
    else setEditing(false);
  }

  const progress =
    item.lessons_total === 0
      ? "還沒有課例"
      : item.lessons_taught === 0
        ? `還沒上，共 ${item.lessons_total} 節課例`
        : `已上 ${item.lessons_taught} 節，共 ${item.lessons_total} 節`;

  return (
    <li className="row">
      <div>
        <h3>
          <span className="num">{index + 1}</span>
          <Link to={`/units/${unit.id}`}>{unit.title}</Link>
        </h3>
        <MetaList
          className="meta"
          items={[
            progress,
            item.last_run_at ? `最近 ${shortDate(item.last_run_at)}` : null,
            item.note ? `這班的備註：${item.note}` : null,
          ]}
        />
      </div>
      <p className="side">
        <Link
          className="text-link is-plain"
          to={`/units/${unit.id}?add=worksheet`}
          aria-label={`把已做好的學習單加入「${unit.title}」`}
        >
          加學習單
        </Link>
        <button
          type="button"
          className="text-link is-plain"
          aria-label={`${item.note ? "改" : "加"}「${unit.title}」的備註`}
          onClick={() => {
            setDraft(item.note);
            setEditing((v) => !v);
          }}
        >
          {item.note ? "改備註" : "加備註"}
        </button>
        <button
          type="button"
          className="text-link is-plain"
          aria-expanded={more}
          aria-label={`「${unit.title}」的順序與移出`}
          onClick={() => setMore((v) => !v)}
        >
          更多
        </button>
      </p>

      {editing && (
        <form className="row-more" onSubmit={saveNote}>
          <label className="field-label" htmlFor={`${id}-note`}>
            這班的備註
          </label>
          <div className="inline-form">
            <input
              id={`${id}-note`}
              value={draft}
              maxLength={CLASS_NOTE_MAX_CHARS}
              placeholder="例如：這班用基礎版"
              disabled={saving}
              onChange={(e) => setDraft(e.target.value)}
            />
            <button type="submit" className="secondary-button" disabled={saving}>
              {saving ? "儲存中…" : "儲存備註"}
            </button>
          </div>
          <ErrorText message={error} />
        </form>
      )}

      {more && (
        <div className="row-more row-tools">
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`把「${unit.title}」往前移`}
            disabled={busy || index === 0}
            onClick={() => onMove(index, index - 1)}
          >
            上移
          </button>
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`把「${unit.title}」往後移`}
            disabled={busy || index === total - 1}
            onClick={() => onMove(index, index + 1)}
          >
            下移
          </button>
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`把「${unit.title}」移出這個班級`}
            disabled={busy}
            onClick={() => onRemove(unit)}
          >
            移出班級
          </button>
        </div>
      )}
    </li>
  );
}
