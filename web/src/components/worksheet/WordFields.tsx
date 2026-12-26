import { useId } from "react";
import type { WsWordExtra } from "../../api/types";
import {
  EXTRAS,
  EXTRAS_LABEL,
  MANY_WORDS,
  MANY_WORDS_NOTE,
  WORDS_HINT,
  WORDS_LABEL,
  orderedExtras,
  parseWords,
} from "../../lib/vocab";
import { ErrorText } from "../common";

/** 要教的字: the box that is the one truth about the words, with its hint and why they cannot be sent. */
export function WordsBox({
  value,
  error,
  disabled,
  onChange,
}: {
  value: string;
  error: string | null;
  disabled: boolean;
  onChange: (text: string) => void;
}) {
  const id = useId();
  return (
    <div className="words-box">
      <textarea
        rows={4}
        aria-label={WORDS_LABEL}
        aria-describedby={`${id}-hint`}
        aria-invalid={error ? true : undefined}
        autoCapitalize="none"
        spellCheck={false}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
      />
      <p className="field-hint" id={`${id}-hint`}>
        {WORDS_HINT}
      </p>
      {!error && parseWords(value).words.length > MANY_WORDS && (
        <p className="quiet-note" role="status">
          {MANY_WORDS_NOTE}
        </p>
      )}
      <ErrorText message={error} />
    </div>
  );
}

/** 加選活動: a checkbox each. */
export function ExtraChecks({
  value,
  disabled,
  onChange,
}: {
  value: readonly WsWordExtra[];
  disabled: boolean;
  onChange: (extras: WsWordExtra[]) => void;
}) {
  return (
    <div className="words-extras" role="group" aria-label={EXTRAS_LABEL}>
      {EXTRAS.map(([id, name]) => (
        <label key={id} className="check-row">
          <input
            type="checkbox"
            checked={value.includes(id)}
            disabled={disabled}
            onChange={(e) =>
              onChange(orderedExtras(e.target.checked ? [...value, id] : value.filter((x) => x !== id)))
            }
          />
          {name}
        </label>
      ))}
    </div>
  );
}
