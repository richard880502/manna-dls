import { useId, useState, type ReactNode, type RefObject } from "react";
import { api, errorMessage } from "../../api/client";
import type { PatternSuggestionRequest, WsPatternApproach } from "../../api/types";
import type { PatternSuggestions } from "../../lib/longMaterial";
import { cleanPattern, parseExamples, patternError } from "../../lib/pattern";
import { PATTERN_LIST, PATTERN_Q, SUGGEST_BUSY, SUGGEST_FAILED, SUGGEST_WORDS, WORDS_DONE } from "../../lib/start";
import { ErrorText } from "../common";
import { ApproachChoice, PatternInputs } from "../worksheet/PatternFields";
import { ExampleSearchButton, RealExamples } from "./RealExamples";
import { StartCard } from "./StartCard";
import type { ExampleProps } from "./WordsCard";
import { useKeyedAsk } from "./useKeyedAsk";

/** 「請 Manna 從文章挑」 for patterns. `key` names the article. */
export function usePatternSuggestions(key: string, keep: (next: PatternSuggestions | null) => void) {
  const { loading, run } = useKeyedAsk(key);
  function ask(body: PatternSuggestionRequest) {
    keep(null);
    return run(async (): Promise<PatternSuggestions> => {
      try {
        const answer = await api.suggestPatterns(body);
        const failed = answer.status !== "shown";
        return {
          key,
          patterns: failed ? [] : answer.patterns,
          message: answer.message ?? (failed || answer.patterns.length === 0 ? SUGGEST_FAILED : null),
          failed,
        };
      } catch (err) {
        return { key, patterns: [], message: errorMessage(err), failed: true };
      }
    }, keep);
  }
  return { loading, ask };
}

/** 「這次要教哪個句型？」: typed, or picked from what Manna finds in the article; and 做法. */
export function PatternCard({
  step,
  headingRef,
  busy,
  pattern,
  setPattern,
  examples,
  setExamples,
  approach,
  setApproach,
  suggestions,
  loading,
  onSuggest,
  onDone,
  finder,
  quiet,
}: {
  step: string;
  headingRef: RefObject<HTMLHeadingElement | null>;
  busy: boolean;
  pattern: string;
  setPattern: (text: string) => void;
  examples: string;
  setExamples: (text: string) => void;
  approach: WsPatternApproach;
  setApproach: (approach: WsPatternApproach) => void;
  /** About the article attached now (null: not asked). */
  suggestions: PatternSuggestions | null;
  loading: boolean;
  onSuggest: () => void;
  onDone: () => void;
  finder: ExampleProps;
  quiet: ReactNode;
}) {
  const id = useId();
  /** 好了 was pressed on what cannot be sent; the messages go when the boxes are right. */
  const [refused, setRefused] = useState(false);
  const badPattern = patternError(pattern);
  const badExamples = parseExamples(examples).error;
  const offered = suggestions?.patterns ?? [];

  return (
    <StartCard step={step} title={PATTERN_Q} headingRef={headingRef}>
      <form
        className="pattern-fields"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          if (busy) return;
          if (badPattern || badExamples) setRefused(true);
          else onDone();
        }}
      >
        <PatternInputs
          pattern={pattern}
          examples={examples}
          patternError={refused ? badPattern : null}
          examplesError={refused ? badExamples : null}
          disabled={busy}
          onPattern={setPattern}
          onExamples={setExamples}
        />
        <div className="start-go">
          <button type="button" className="secondary-button" disabled={busy || loading} onClick={onSuggest}>
            {SUGGEST_WORDS}
          </button>
          <ExampleSearchButton
            disabled={busy || finder.loading}
            onClick={() => {
              if (badPattern) setRefused(true);
              else finder.onSearch();
            }}
          />
        </div>
        {loading && (
          <p className="quiet-note" role="status">
            {SUGGEST_BUSY}
          </p>
        )}
        {suggestions?.failed && <ErrorText message={suggestions.message} />}
        {suggestions && !suggestions.failed && suggestions.message && (
          <p className="quiet-note" role="status">
            {suggestions.message}
          </p>
        )}
        {offered.length > 0 && (
          <fieldset className="pattern-choice">
            <legend>{PATTERN_LIST}</legend>
            {offered.map((s, i) => (
              <label key={s.pattern} className="start-word">
                <input
                  type="radio"
                  name={id}
                  aria-label={s.pattern}
                  aria-describedby={`${id}-${i}`}
                  checked={cleanPattern(pattern) === cleanPattern(s.pattern)}
                  disabled={busy}
                  onChange={() => setPattern(s.pattern)}
                />
                <span id={`${id}-${i}`}>
                  <span className="start-option-title" lang="en">
                    {s.pattern}
                  </span>
                  {s.sentences.map((sentence) => (
                    <span key={sentence} className="start-word-sentence" lang="en">
                      {sentence}
                    </span>
                  ))}
                  <span className="start-option-hint">{s.reason_zh}</span>
                </span>
              </label>
            ))}
          </fieldset>
        )}
        <RealExamples subject={{ pattern: cleanPattern(pattern) }} disabled={busy} {...finder} />
        <ApproachChoice value={approach} disabled={busy} onChange={setApproach} />
        <div className="start-go">
          <button type="submit" className="primary-button" disabled={busy}>
            {WORDS_DONE}
          </button>
        </div>
      </form>
      {quiet}
    </StartCard>
  );
}
