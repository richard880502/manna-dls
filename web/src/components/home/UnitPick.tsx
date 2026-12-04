import { useId } from "react";
import type { Unit } from "../../api/types";

/** The units, the one worked on last first. */
export function byActivity(units: Unit[]): Unit[] {
  return [...units].sort((a, b) => Date.parse(b.last_activity_at) - Date.parse(a.last_activity_at) || b.id - a.id);
}

export const UNIT_PICK_LABEL = "這是哪個單元的？（可以不選）";
export const UNIT_PICK_NONE = "不選";
export const UNIT_PICK_HINT = "選了單元，Manna 設計學習單時會參考你寫的單元想法。";

/**
 * The unit to send. A choice stands while the list is still coming or did not come (the server
 * refuses a unit that is not hers); once the list is here, a kept choice of a unit since deleted
 * is dropped, as the field then shows.
 */
export const pickedUnit = (units: Unit[] | null, id: number | null): number | null =>
  units === null || units.some((u) => u.id === id) ? id : null;

/**
 * 「這是哪個單元的？」 where a 備課對話 starts: the unit whose 單元想法 the worksheets made in it are
 * designed with. Nothing is asked of a teacher without units.
 */
export function UnitPick({
  units,
  value,
  disabled,
  onChange,
}: {
  units: Unit[] | null;
  value: number | null;
  disabled: boolean;
  onChange: (unitId: number | null) => void;
}) {
  const id = useId();
  if (!units || units.length === 0) return null;
  return (
    <div className="create-field unit-pick">
      <label className="field-label" htmlFor={id}>
        {UNIT_PICK_LABEL}
      </label>
      <select
        id={id}
        className="create-select"
        value={value === null ? "" : String(value)}
        disabled={disabled}
        aria-describedby={`${id}-hint`}
        onChange={(e) => onChange(e.target.value === "" ? null : Number(e.target.value))}
      >
        <option value="">{UNIT_PICK_NONE}</option>
        {byActivity(units).map((unit) => (
          <option key={unit.id} value={unit.id}>
            {unit.title}
          </option>
        ))}
      </select>
      <p className="field-hint" id={`${id}-hint`}>
        {UNIT_PICK_HINT}
      </p>
    </div>
  );
}
