import { api } from "../../api/client";
import {
  CONTEXT,
  HIDDEN_LINE,
  HIDE,
  LICENCE,
  OPEN_SOURCE,
  UNHIDE,
  sourceLine,
  type PickedExample,
} from "../../lib/realExamples";
import type { ExampleHit } from "../../api/types";
import { useAction } from "../../lib/useAction";
import { ErrorText } from "../common";

/** A found sentence, or a pick the last search does not list (it has no `parts`). */
export type Row = PickedExample & Partial<Pick<ExampleHit, "parts">>;

/** One sentence: its tick, where it is from, and (not for exams) the page, what is around it and 隱藏. */
export function ExampleRow({
  id,
  row,
  checked,
  disabled,
  hidden,
  onTick,
  onHidden,
}: {
  /** Unique in the page; the checkbox is `${id}-box`. */
  id: string;
  row: Row;
  checked: boolean;
  disabled: boolean;
  hidden: boolean;
  onTick: (on: boolean) => void;
  /** 隱藏 and 復原 (null: the teacher does not manage the knowledge base, or an exam sentence). */
  onHidden: ((hidden: boolean) => void) | null;
}) {
  const { busy, error, run } = useAction();
  const corpus = row.source !== "exam";
  const around = row.before || row.after;

  async function toggleHidden() {
    const done = await run(() => api.knowledge.setExampleHidden(row.key ?? "", !hidden));
    if (done.ok) onHidden?.(done.value.hidden);
  }

  return (
    // Focusable so that 再看 N 句 can land here when the box itself is disabled.
    <div className="example-row" id={id} tabIndex={-1}>
      <label className="start-word">
        <input
          id={`${id}-box`}
          type="checkbox"
          aria-labelledby={`${id}-text`}
          aria-describedby={`${id}-source`}
          checked={checked}
          disabled={disabled || hidden}
          onChange={(e) => onTick(e.target.checked)}
        />
        <span>
          <span id={`${id}-text`} className="start-word-sentence" lang="en">
            {row.parts ? row.parts.map((p, n) => (p.hit ? <mark key={n}>{p.text}</mark> : p.text)) : row.text}
          </span>
          <span id={`${id}-source`} className="start-option-hint">
            {sourceLine(row)}
          </span>
        </span>
      </label>
      {corpus && (
        <div className="example-more">
          {row.credit?.url && (
            <a
              className="text-link"
              href={row.credit.url}
              target="_blank"
              rel="noopener"
              aria-label={`${OPEN_SOURCE}：${row.text}`}
            >
              {OPEN_SOURCE}
            </a>
          )}
          {row.credit?.licence_url && (
            <a
              className="text-link"
              href={row.credit.licence_url}
              target="_blank"
              rel="noopener"
              aria-label={`${LICENCE}：${row.credit.licence}`}
            >
              {row.credit.licence}
            </a>
          )}
          {onHidden && (
            <button
              type="button"
              className="text-link is-plain"
              disabled={busy}
              aria-label={`${hidden ? UNHIDE : HIDE}：${row.text}`}
              onClick={() => void toggleHidden()}
            >
              {hidden ? UNHIDE : HIDE}
            </button>
          )}
          {around && (
            <details>
              <summary aria-label={`${CONTEXT}：${row.text}`}>{CONTEXT}</summary>
              <p lang="en">
                {row.before} <strong>{row.text}</strong> {row.after}
              </p>
            </details>
          )}
        </div>
      )}
      {hidden && (
        <p className="quiet-note" role="status">
          {HIDDEN_LINE}
        </p>
      )}
      <ErrorText message={error} />
    </div>
  );
}
