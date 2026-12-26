import { useId } from "react";
import type { WsWordExtra } from "../../api/types";
import {
  EXTRAS,
  EXTRAS_ALIKE,
  EXTRAS_LABEL,
  EXTRAS_UNRELATED,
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

/**
 * 加選活動: a checkbox each, with what it is for. The same list on 可以開始了, the settings page and
 * under a finished sheet, where `onSheet` are the ones it has already (not offered again).
 */
export function ExtraChecks({
  value,
  onSheet = [],
  unrelated,
  disabled,
  onChange,
}: {
  value: readonly WsWordExtra[];
  onSheet?: readonly WsWordExtra[];
  /** The material is a section of vocabulary questions: its words may have nothing in common. */
  unrelated: boolean;
  disabled: boolean;
  onChange: (extras: WsWordExtra[]) => void;
}) {
  const ids = useId();
  const offered = EXTRAS.filter(([id]) => !onSheet.includes(id));
  const has = (id: WsWordExtra) => value.includes(id) || onSheet.includes(id);
  const alike = (value.includes("sorting") || value.includes("mind_map")) && has("sorting") && has("mind_map");
  const isMap = (id: WsWordExtra) => id === "mind_map" || id === "relation_map";
  return (
    <div className="words-extras" role="group" aria-label={EXTRAS_LABEL}>
      {offered.map(([id, name, hint]) => (
        <label key={id} className="check-row">
          <input
            type="checkbox"
            aria-labelledby={`${ids}-${id}`}
            aria-describedby={`${ids}-${id}-hint${unrelated && isMap(id) ? ` ${ids}-unrelated` : ""}`}
            checked={value.includes(id)}
            disabled={disabled}
            onChange={(e) =>
              onChange(orderedExtras(e.target.checked ? [...value, id] : value.filter((x) => x !== id)))
            }
          />
          <span>
            <span className="words-extra-name" id={`${ids}-${id}`}>
              {name}
            </span>{" "}
            <span className="words-extra-hint" id={`${ids}-${id}-hint`}>
              {hint}
            </span>
          </span>
        </label>
      ))}
      {unrelated && offered.some(([id]) => isMap(id)) && (
        <p className="field-hint" id={`${ids}-unrelated`}>
          {EXTRAS_UNRELATED}
        </p>
      )}
      <p className="field-hint" role="status">
        {alike ? EXTRAS_ALIKE : ""}
      </p>
    </div>
  );
}
