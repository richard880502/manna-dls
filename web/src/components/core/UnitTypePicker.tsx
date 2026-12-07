import { useId, useRef, useState } from "react";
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
  const hintId = useId();
  const [chosen, setChosen] = useState<UnitType | null>(value);
  const [lastValue, setLastValue] = useState<UnitType | null>(value);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const queued = useRef<UnitType | null>(null);
  const running = useRef(false);

  // Adopt the parent's value during render (no effect), and only while idle, so a
  // save in flight never rewrites the radio the teacher just picked.
  if (value !== lastValue && !saving) {
    setLastValue(value);
    setChosen(value);
  }

  async function choose(type: UnitType) {
    setChosen(type);
    if (running.current) {
      // One request at a time: remember only the latest choice, send it when this one ends.
      queued.current = type;
      return;
    }
    running.current = true;
    setSaving(true);
    setSaved(false);
    setError(null);
    try {
      await onChange(type);
      while (queued.current !== null) {
        const next = queued.current;
        queued.current = null;
        await onChange(next);
      }
      setSaved(true);
    } catch (err) {
      // An error stops the queue.
      queued.current = null;
      setError(errorMessage(err));
    } finally {
      running.current = false;
      setSaving(false);
    }
  }

  return (
    <fieldset className="unit-type-picker" aria-describedby={hintId}>
      <legend>單元類型</legend>
      <div className="unit-type-options">
        {UNIT_TYPES.map((t) => (
          <label key={t}>
            <input
              type="radio"
              name={name}
              value={t}
              checked={chosen === t}
              onChange={() => void choose(t)}
            />
            {UNIT_TYPE_LABELS[t]}
          </label>
        ))}
      </div>
      {saved && !saving && (
        <span className="saved-note" role="status">
          已儲存
        </span>
      )}
      <ErrorText message={error} />
      <p className="field-hint" id={hintId}>
        選了之後，「需要協助」第 2 層會優先找同一類型單元的例子。
      </p>
    </fieldset>
  );
}
