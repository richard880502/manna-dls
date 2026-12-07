import { useId, useState } from "react";
import { errorMessage } from "../../api/client";
import type { UnitType } from "../../api/types";
import { UNIT_TYPES, UNIT_TYPE_LABELS } from "../../lib/core";
import { ErrorText } from "../common";

interface UnitTypePickerProps {
  value: UnitType | null;
  onChange: (type: UnitType) => Promise<void>;
}

/** Radio group for the unit type; the server uses it to pick a layer-2 example (#286). */
export function UnitTypePicker({ value, onChange }: UnitTypePickerProps) {
  const name = useId();
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function choose(type: UnitType) {
    setSaving(true);
    setSaved(false);
    setError(null);
    try {
      await onChange(type);
      setSaved(true);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <fieldset className="unit-type-picker">
      <legend>單元類型</legend>
      <div className="unit-type-options">
        {UNIT_TYPES.map((t) => (
          <label key={t}>
            <input
              type="radio"
              name={name}
              value={t}
              checked={value === t}
              disabled={saving}
              onChange={() => void choose(t)}
            />
            {UNIT_TYPE_LABELS[t]}
          </label>
        ))}
      </div>
      {saved && (
        <span className="saved-note" role="status">
          已儲存
        </span>
      )}
      <ErrorText message={error} />
      <p className="field-hint">選了之後，「需要協助」第 2 層會優先找同一類型單元的例子。</p>
    </fieldset>
  );
}
