import { useId, type ReactNode, type RefObject } from "react";
import { ANSWERS_LABEL, EDIT, NO_EDIT } from "../../lib/start";
import type { StepKey } from "../../lib/start";

/** One question of the guided start: the small step line, the question (an h2 that can take focus), and what answers it. */
export function StartCard({
  step,
  title,
  headingRef,
  children,
}: {
  step: string;
  title: string;
  headingRef: RefObject<HTMLHeadingElement | null>;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section className="start-card" aria-labelledby={id}>
      <p className="start-step">{step}</p>
      <h2 id={id} ref={headingRef} tabIndex={-1}>
        {title}
      </h2>
      {children}
    </section>
  );
}

/** The options of a card: a group named by the question. */
export function StartOptions({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="start-options" role="group" aria-label={label}>
      {children}
    </div>
  );
}

/**
 * One answer of a card. The accessible name is exactly the title: the tag sits outside the element
 * the button is labelled by, so 「上次用這個」 is never read as part of the choice.
 */
export function StartOption({
  title,
  hint,
  tag,
  disabled,
  onClick,
}: {
  title: string;
  hint?: string;
  tag?: string;
  disabled?: boolean;
  onClick: () => void;
}) {
  const id = useId();
  return (
    <button
      type="button"
      className="start-option"
      aria-labelledby={`${id}-title`}
      aria-describedby={hint ? `${id}-hint` : undefined}
      disabled={disabled}
      onClick={onClick}
    >
      <span className="start-option-head">
        <span className="start-option-title" id={`${id}-title`}>
          {title}
        </span>
        {tag && <span className="start-option-tag">{tag}</span>}
      </span>
      {hint && (
        <span className="start-option-hint" id={`${id}-hint`}>
          {hint}
        </span>
      )}
    </button>
  );
}

/** The quiet way out of a card opened again: 不改了. */
export function NoEdit({ onClick }: { onClick: () => void }) {
  return (
    <div className="start-quiet">
      <button type="button" className="text-link is-plain" onClick={onClick}>
        {NO_EDIT}
      </button>
    </div>
  );
}

/**
 * What was answered so far, each with 改 (her answers above the card); with `label` and `className`,
 * the same list of rows for 這次的設定 inside the last card.
 */
export function StartAnswers<K extends string = StepKey>({
  rows,
  disabled,
  onEdit,
  label = ANSWERS_LABEL,
  className = "start-answers",
}: {
  rows: Array<{ key: K; label: string; value: string }>;
  disabled: boolean;
  onEdit: (key: K) => void;
  label?: string;
  className?: string;
}) {
  if (rows.length === 0) return null;
  return (
    <ul className={className} aria-label={label}>
      {rows.map((row) => (
        <li key={row.key}>
          <span className="start-answer-label">{row.label}</span>
          <span className="start-answer-value">{row.value}</span>
          <button
            type="button"
            className="text-link is-plain"
            aria-label={`${EDIT}${row.label}`}
            disabled={disabled}
            onClick={() => onEdit(row.key)}
          >
            {EDIT}
          </button>
        </li>
      ))}
    </ul>
  );
}
