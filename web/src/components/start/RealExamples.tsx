import { useId, useState } from "react";
import type { ExamHit } from "../../api/types";
import {
  EXAMS_BUSY,
  EXAMS_LABEL,
  FIND_EXAMS,
  NO_PATTERN_HIT,
  chosenLine,
  exampleLimit,
  livePicks,
  moreLine,
  noWordHit,
  replaceLive,
  sameWord,
  sourceLine,
  type ExamSearch,
  type ExamSubject,
  type PickedExample,
} from "../../lib/realExamples";
import { ErrorText } from "../common";

export function ExamSearchButton({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  return (
    <button type="button" className="secondary-button" disabled={disabled} onClick={onClick}>
      {FIND_EXAMS}
    </button>
  );
}

/** One row: a found sentence, or a pick the last search does not list (it has no `parts`). */
type Row = PickedExample & Partial<Pick<ExamHit, "parts">>;

const same = (a: PickedExample, b: PickedExample): boolean =>
  a.material_id === b.material_id && a.text === b.text && sameWord(a.word ?? "", b.word ?? "");

/**
 * What 「找歷屆試題」 found, one ticked row each, a group per word. Ticked sentences are listed also
 * without a search (the settings page's stored ones).
 */
export function RealExamples({
  subject,
  search,
  loading,
  picks,
  disabled,
  onPicks,
}: {
  subject: ExamSubject;
  search: ExamSearch | null;
  loading: boolean;
  /** Every pick kept, also ones that do not count now. */
  picks: readonly PickedExample[];
  disabled: boolean;
  onPicks: (next: PickedExample[]) => void;
}) {
  const id = useId();
  /** Unticked rows that no search lists: they stay, so a slip of the finger can be undone. */
  const [unticked, setUnticked] = useState<PickedExample[]>([]);
  const words = "words" in subject;
  const live = livePicks(picks, subject);
  const limit = exampleLimit(subject);
  // An answer about another pattern, or about the other kind of sheet, is not shown.
  const answer = search && (search.pattern === null ? words : "pattern" in subject && search.pattern === subject.pattern) ? search : null;
  const rest = [...live, ...livePicks(unticked, subject)];

  const groups = (words ? subject.words : [null]).flatMap((word) => {
    const group = answer?.groups.find((g) => (word === null ? true : g.word !== null && sameWord(g.word, word)));
    const rows: Row[] = (group?.hits ?? []).map(({ parts, ...hit }) => ({
      ...hit,
      parts,
      source: "exam",
      ...(word === null ? { pattern: (subject as { pattern: string }).pattern } : { word }),
    }));
    for (const pick of rest) {
      const ofGroup = word === null || sameWord(pick.word ?? "", word);
      if (ofGroup && !rows.some((r) => same(r, pick))) rows.push(pick);
    }
    return group || rows.length > 0 ? [{ word, rows, more: group?.more ?? 0, searched: group !== undefined }] : [];
  });

  function tick(row: Row, on: boolean) {
    const { parts, ...pick } = row;
    if (!on && !parts) setUnticked((now) => [...now.filter((p) => !same(p, pick)), pick]);
    onPicks(replaceLive(picks, subject, on ? [...live, pick] : live.filter((p) => !same(p, pick))));
  }

  return (
    <div className="real-examples">
      {loading && (
        <p className="quiet-note" role="status">
          {EXAMS_BUSY}
        </p>
      )}
      {answer?.failed && <ErrorText message={answer.message} />}
      {answer && !answer.failed && answer.message && (
        <p className="quiet-note" role="status">
          {answer.message}
        </p>
      )}
      {groups.map(({ word, rows, more, searched }, g) => (
        <fieldset key={word ?? ""} className="pattern-choice">
          {word === null ? (
            <legend className="sr-only">{EXAMS_LABEL}</legend>
          ) : (
            <legend className="start-option-title" lang="en">
              {word}
            </legend>
          )}
          {rows.map((row, i) => {
            const checked = live.some((p) => same(p, row));
            const textId = `${id}-${g}-${i}`;
            return (
              <label key={`${row.material_id}:${row.text}`} className="start-word">
                <input
                  type="checkbox"
                  aria-labelledby={textId}
                  aria-describedby={`${textId}-source`}
                  checked={checked}
                  disabled={disabled || (!checked && live.length >= limit)}
                  onChange={(e) => tick(row, e.target.checked)}
                />
                <span>
                  <span id={textId} className="start-word-sentence" lang="en">
                    {row.parts ? row.parts.map((p, n) => (p.hit ? <mark key={n}>{p.text}</mark> : p.text)) : row.text}
                  </span>
                  <span id={`${textId}-source`} className="start-option-hint">
                    {sourceLine(row)}
                  </span>
                </span>
              </label>
            );
          })}
          {/* The search's own message already says why there is nothing. */}
          {searched && rows.length === 0 && !answer?.message && (
            <p className="quiet-note">{word === null ? NO_PATTERN_HIT : noWordHit(word)}</p>
          )}
          {more > 0 && <p className="quiet-note">{moreLine(more)}</p>}
        </fieldset>
      ))}
      {live.length > 0 && (
        <p className="quiet-note" role="status">
          {chosenLine(live.length, limit)}
        </p>
      )}
    </div>
  );
}
