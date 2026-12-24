import { useId, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useApp } from "../../context/AppContext";
import { can } from "../../lib/permissions";
import {
  ADD_NOTE,
  EXAMPLES_BUSY,
  EXAMPLES_LABEL,
  FIND_EXAMPLES,
  LEVEL_NOTE,
  SHELF_PICKER,
  SHELVES,
  attributionHint,
  chosenLine,
  exampleLimit,
  fromCorpus,
  livePicks,
  moreLine,
  noHit,
  replaceLive,
  samePick,
  sameWord,
  shelfOf,
  showMoreLine,
  type ExampleSearch,
  type ExampleSubject,
  type PickedExample,
} from "../../lib/realExamples";
import { ErrorText } from "../common";
import { ExampleRow, type Row } from "./ExampleRow";
import type { ExampleView } from "./useExampleSentences";

export function ExampleSearchButton({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  return (
    <button type="button" className="secondary-button" disabled={disabled} onClick={onClick}>
      {FIND_EXAMPLES}
    </button>
  );
}

/** How many sentences of a word are listed before 再看 N 句. */
const FIRST = 8;

/**
 * What 「找例句」 found, one ticked row each, a group per word, one shelf at a time. Ticked sentences
 * are listed also without a search (the settings page's stored ones).
 */
export function RealExamples({
  subject,
  search,
  loading,
  picks,
  view,
  disabled,
  onPicks,
}: {
  subject: ExampleSubject;
  search: ExampleSearch | null;
  loading: boolean;
  /** Every pick kept, also ones that do not count now. */
  picks: readonly PickedExample[];
  view: ExampleView;
  disabled: boolean;
  onPicks: (next: PickedExample[]) => void;
}) {
  const id = useId();
  const { teacher } = useApp();
  /** Unticked rows that no search lists: they stay, so a slip of the finger can be undone. */
  const [unticked, setUnticked] = useState<PickedExample[]>([]);
  /** The groups of this answer that 再看 N 句 opened. */
  const [opened, setOpened] = useState<{ of: ExampleSearch | null; keys: string[] }>({ of: null, keys: [] });
  // 隱藏 answers later: it unticks in the picks as they are then.
  const now = useRef(picks);
  useLayoutEffect(() => {
    now.current = picks;
  }, [picks]);
  const words = "words" in subject;
  const live = livePicks(picks, subject);
  const limit = exampleLimit(subject);
  // An answer about another pattern, or about the other kind of sheet, is not shown.
  const answer = search && (search.pattern === null ? words : "pattern" in subject && search.pattern === subject.pattern) ? search : null;
  const rest = [...live, ...livePicks(unticked, subject)];

  const asked = words ? subject.words : [null];
  const found = asked.map((word) =>
    answer?.groups.find((g) => (word === null ? true : g.word !== null && sameWord(g.word, word))),
  );
  const counts = SHELVES.map(([shelf]) =>
    found.reduce((n, group) => {
      const hits = group?.shelves.find((s) => s.shelf === shelf);
      return n + (hits ? hits.hits.length + hits.more : 0);
    }, 0),
  );
  /** null: no search to choose among, so every ticked sentence is listed. */
  const shelf =
    answer && !answer.failed && answer.groups.length > 0
      ? (view.shelf ?? SHELVES[Math.max(0, counts.findIndex((n) => n > 0))]![0])
      : null;
  const shelfMessage = shelf && found.flatMap((g) => g?.shelves ?? []).find((s) => s.shelf === shelf && s.message)?.message;
  const openedKeys = opened.of === answer ? opened.keys : [];

  const groups = asked.flatMap((word, g) => {
    const group = found[g];
    const hits = group?.shelves.find((s) => s.shelf === shelf);
    const rows: Row[] = (hits?.hits ?? []).map((hit) => ({
      ...hit,
      ...(word === null ? { pattern: (subject as { pattern: string }).pattern } : { word }),
    }));
    for (const pick of rest) {
      const ofGroup = word === null || sameWord(pick.word ?? "", word);
      const ofShelf = shelf === null || shelfOf(pick) === shelf;
      if (ofGroup && ofShelf && !rows.some((r) => samePick(r, pick))) rows.push(pick);
    }
    const searched = group !== undefined && shelf !== null;
    return searched || rows.length > 0 ? [{ word, rows, more: hits?.more ?? 0, searched }] : [];
  });

  const isLive = (row: Row) => live.some((p) => samePick(p, row));
  const corpus = live.filter(fromCorpus);
  const noted = corpus.length > 0 && corpus.every((p) => p.note);
  /** Those whose licence asks for a source that the sheet would not print. */
  const uncredited = corpus.filter((p) => !p.note && p.credit?.attribution).length;

  function tick(row: Row, on: boolean) {
    const { parts, ...pick } = row;
    if (!on && !parts) setUnticked((all) => [...all.filter((p) => !samePick(p, pick)), pick]);
    // One choice of 加入來源註記 for all of them, also for ones ticked later.
    const added = fromCorpus(pick) && corpus.length > 0 ? { ...pick, note: noted } : pick;
    onPicks(replaceLive(picks, subject, on ? [...live, added] : live.filter((p) => !samePick(p, pick))));
  }

  function hide(row: Row, hidden: boolean) {
    view.setHidden(row.key ?? "", hidden);
    if (!hidden) return;
    const all = livePicks(now.current, subject);
    const gone = all.filter((p) => p.key === row.key);
    if (gone.length === 0) return;
    // A row no search lists stays, to be brought back.
    if (!row.parts) setUnticked((kept) => [...kept.filter((p) => !gone.some((q) => samePick(p, q))), ...gone]);
    onPicks(replaceLive(now.current, subject, all.filter((p) => p.key !== row.key)));
  }

  /** Lists the rest of a word's sentences and puts the focus on the first of them. */
  function showMore(key: string, first: string) {
    flushSync(() => setOpened({ of: answer, keys: [...openedKeys, key] }));
    const box = document.getElementById(`${first}-box`) as HTMLInputElement | null;
    (box && !box.disabled ? box : document.getElementById(first))?.focus();
  }

  const manages = can(teacher, "manage_knowledge");

  return (
    <div className="real-examples">
      {loading && (
        <p className="quiet-note" role="status">
          {EXAMPLES_BUSY}
        </p>
      )}
      {answer?.failed && <ErrorText message={answer.message} />}
      {answer && !answer.failed && answer.message && (
        <p className="quiet-note" role="status">
          {answer.message}
        </p>
      )}
      {shelf && (
        <div className="segmented example-shelves" role="radiogroup" aria-label={SHELF_PICKER}>
          {SHELVES.map(([option, name], i) => (
            <label key={option}>
              <input
                className="overlay-input"
                type="radio"
                name={`${id}-shelf`}
                checked={shelf === option}
                onChange={() => view.setShelf(option)}
              />
              <span className="segmented-option">
                {name}
                <span>（{counts[i]}）</span>
              </span>
            </label>
          ))}
        </div>
      )}
      {shelfMessage && (
        <p className="quiet-note" role="status">
          {shelfMessage}
        </p>
      )}
      {groups.map(({ word, rows, more, searched }, g) => {
        const key = `${shelf}|${word ?? ""}`;
        const open = shelf === null || openedKeys.includes(key);
        const rowId = (i: number) => `${id}-${g}-${shelf}-${i}`;
        const shown = rows.map((row, i) => ({ row, i })).filter(({ row, i }) => open || i < FIRST || isLive(row));
        const held = rows.length - shown.length;
        return (
          <fieldset key={word ?? ""} className="pattern-choice">
            {word === null ? (
              <legend className="sr-only">{EXAMPLES_LABEL}</legend>
            ) : (
              <legend className="start-option-title" lang="en">
                {word}
              </legend>
            )}
            {shown.map(({ row, i }) => {
              const checked = isLive(row);
              return (
                <ExampleRow
                  key={`${row.source}:${row.material_id}:${row.key}:${row.text}`}
                  id={rowId(i)}
                  row={row}
                  checked={checked}
                  disabled={disabled || (!checked && live.length >= limit)}
                  hidden={fromCorpus(row) && view.hidden.has(row.key ?? "")}
                  onTick={(on) => tick(row, on)}
                  onHidden={manages && fromCorpus(row) ? (hidden) => hide(row, hidden) : null}
                />
              );
            })}
            {/* The search's own message, or the shelf's, already says why there is nothing. */}
            {searched && rows.length === 0 && !answer?.message && !shelfMessage && (
              <p className="quiet-note">{noHit(shelf!, word)}</p>
            )}
            {held > 0 && (
              <button
                type="button"
                className="text-link is-plain example-show-more"
                onClick={() => showMore(key, rowId(rows.findIndex((row, i) => i >= FIRST && !isLive(row))))}
              >
                {showMoreLine(held)}
              </button>
            )}
            {more > 0 && <p className="quiet-note">{moreLine(more)}</p>}
          </fieldset>
        );
      })}
      {shelf !== null && shelf !== "exam" && groups.some((g) => g.rows.length > 0) && (
        <p className="quiet-note">{LEVEL_NOTE}</p>
      )}
      {corpus.length > 0 && (
        <div className="example-note">
          <label className="check-row">
            <input
              type="checkbox"
              checked={noted}
              disabled={disabled}
              aria-describedby={uncredited > 0 ? `${id}-note` : undefined}
              onChange={(e) =>
                onPicks(
                  replaceLive(
                    picks,
                    subject,
                    live.map((p) => (fromCorpus(p) ? { ...p, note: e.target.checked } : p)),
                  ),
                )
              }
            />
            {ADD_NOTE}
          </label>
          {uncredited > 0 && (
            <p id={`${id}-note`} className="field-hint">
              {attributionHint(uncredited)}
            </p>
          )}
        </div>
      )}
      {live.length > 0 && (
        <p className="quiet-note" role="status">
          {chosenLine(live, limit)}
        </p>
      )}
    </div>
  );
}
