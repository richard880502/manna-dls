import { useId } from "react";
import type { WsPatternApproach } from "../../api/types";
import {
  APPROACHES,
  APPROACH_Q,
  EXAMPLES_HINT,
  EXAMPLES_LABEL,
  PATTERN_LABEL,
  PATTERN_PLACEHOLDER,
  RULE_FIELDS,
  RULE_MAX,
  RULE_TOO_LONG,
  type Rule,
} from "../../lib/pattern";
import { ErrorText } from "../common";

/** The pattern and the textbook's sentences, with why they cannot be sent. */
export function PatternInputs({
  pattern,
  examples,
  patternError,
  examplesError,
  disabled,
  onPattern,
  onExamples,
}: {
  pattern: string;
  examples: string;
  patternError: string | null;
  examplesError: string | null;
  disabled: boolean;
  onPattern: (text: string) => void;
  onExamples: (text: string) => void;
}) {
  const id = useId();
  return (
    <div className="pattern-fields">
      <label htmlFor={`${id}-pattern`}>{PATTERN_LABEL}</label>
      <input
        id={`${id}-pattern`}
        type="text"
        lang="en"
        autoCapitalize="none"
        spellCheck={false}
        placeholder={PATTERN_PLACEHOLDER}
        aria-invalid={patternError ? true : undefined}
        value={pattern}
        disabled={disabled}
        onChange={(e) => onPattern(e.target.value)}
      />
      <ErrorText message={patternError} />
      <label htmlFor={`${id}-examples`}>{EXAMPLES_LABEL}</label>
      <textarea
        id={`${id}-examples`}
        rows={3}
        lang="en"
        aria-describedby={`${id}-hint`}
        aria-invalid={examplesError ? true : undefined}
        value={examples}
        disabled={disabled}
        onChange={(e) => onExamples(e.target.value)}
      />
      <p className="field-hint" id={`${id}-hint`}>
        {EXAMPLES_HINT}
      </p>
      <ErrorText message={examplesError} />
    </div>
  );
}

/** 「學生怎麼學？」 */
export function ApproachChoice({
  value,
  disabled,
  onChange,
}: {
  value: WsPatternApproach;
  disabled: boolean;
  onChange: (approach: WsPatternApproach) => void;
}) {
  const id = useId();
  return (
    <fieldset className="pattern-choice">
      <legend>{APPROACH_Q}</legend>
      {APPROACHES.map((a) => (
        <label key={a.id} className="start-word">
          <input
            type="radio"
            name={id}
            aria-label={a.label}
            aria-describedby={`${id}-${a.id}`}
            checked={value === a.id}
            disabled={disabled}
            onChange={() => onChange(a.id)}
          />
          <span>
            <span className="start-option-title">{a.label}</span>
            <span className="start-option-hint" id={`${id}-${a.id}`}>
              {a.hint}
            </span>
          </span>
        </label>
      ))}
    </fieldset>
  );
}

/** 形式、意思、用法, as the teacher may change them. */
export function RuleFields({
  value,
  disabled,
  onChange,
}: {
  value: Rule;
  disabled: boolean;
  onChange: (value: Rule) => void;
}) {
  const id = useId();
  return (
    <div className="pattern-fields">
      {RULE_FIELDS.map((f) => {
        const long = [...value[f.id].trim()].length > RULE_MAX;
        return (
          <div key={f.id} className="pattern-fields">
            <label htmlFor={`${id}-${f.id}`}>{f.label}</label>
            <textarea
              id={`${id}-${f.id}`}
              rows={2}
              lang="en"
              aria-invalid={long ? true : undefined}
              value={value[f.id]}
              disabled={disabled}
              onChange={(e) => onChange({ ...value, [f.id]: e.target.value })}
            />
            <ErrorText message={long ? RULE_TOO_LONG : null} />
          </div>
        );
      })}
    </div>
  );
}
