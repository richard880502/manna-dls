import { useState, type ReactNode, type RefObject } from "react";
import { api, errorMessage } from "../../api/client";
import type { WordSuggestionRequest } from "../../api/types";
import type { WordSuggestions } from "../../lib/longMaterial";
import {
  SUGGEST_ALL,
  SUGGEST_BUSY,
  SUGGEST_FAILED,
  SUGGEST_LIST,
  SUGGEST_WORDS,
  WORDS_DONE,
  WORDS_MISSING,
  WORDS_Q,
  WORD_COUNT_CUSTOM,
  WORD_COUNT_ERROR,
  WORD_COUNT_HINT,
  WORD_COUNT_LABEL,
  WORD_COUNT_Q,
  wordLevel,
} from "../../lib/start";
import type { ExampleSearch, PickedExample } from "../../lib/realExamples";
import { loadWordCount, saveWordCount } from "../../lib/storage";
import { addWord, hasWord, parseWords, removeWord } from "../../lib/vocab";
import { ErrorText } from "../common";
import { WordsBox } from "../worksheet/WordFields";
import { ExampleSearchButton, RealExamples } from "./RealExamples";
import { StartCard } from "./StartCard";
import type { ExampleView } from "./useExampleSentences";
import { useKeyedAsk } from "./useKeyedAsk";

/** The word counts offered; any other is typed in. */
const COUNT_PRESETS = [5, 8, 10, 12, 15];

/** 「請 Manna 從文章挑」. `key` names the article. */
export function useWordSuggestions(key: string, keep: (next: WordSuggestions | null) => void) {
  const { loading, run } = useKeyedAsk(key);
  function ask(body: WordSuggestionRequest) {
    keep(null);
    return run(async (): Promise<WordSuggestions> => {
      try {
        const answer = await api.suggestWords(body);
        const failed = answer.status !== "shown";
        return {
          key,
          words: failed ? [] : answer.words,
          message: answer.message ?? (failed || answer.words.length === 0 ? SUGGEST_FAILED : null),
          failed,
        };
      } catch (err) {
        return { key, words: [], message: errorMessage(err), failed: true };
      }
    }, keep);
  }
  return { loading, ask };
}

/** 「找例句」 on a card: what the guided start keeps of it. */
export interface ExampleProps {
  search: ExampleSearch | null;
  loading: boolean;
  picks: readonly PickedExample[];
  view: ExampleView;
  onPicks: (next: PickedExample[]) => void;
  onSearch: () => void;
}

/** 「這次要教哪些字？」: the box, and what Manna suggests from the article to tick into it. */
export function WordsCard({
  step,
  headingRef,
  busy,
  words,
  setWords,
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
  words: string;
  setWords: (text: string) => void;
  /** About the article attached now (null: not asked). */
  suggestions: WordSuggestions | null;
  loading: boolean;
  onSuggest: (count: number) => void;
  onDone: () => void;
  finder: ExampleProps;
  quiet: ReactNode;
}) {
  /** 好了 was pressed on what cannot be sent; the message goes when the box changes. */
  const [refused, setRefused] = useState(false);
  const [savedCount] = useState(loadWordCount);
  const preset = COUNT_PRESETS.includes(savedCount);
  const [choice, setChoice] = useState(preset ? String(savedCount) : WORD_COUNT_CUSTOM);
  const [customCount, setCustomCount] = useState(preset ? "" : String(savedCount));
  const [countError, setCountError] = useState<string | null>(null);
  const askCount = () => {
    const count = choice === WORD_COUNT_CUSTOM ? Number(customCount) : Number(choice);
    if (!Number.isInteger(count) || count < 1 || count > 30) {
      setCountError(WORD_COUNT_ERROR);
      return;
    }
    setCountError(null);
    saveWordCount(count);
    onSuggest(count);
  };
  const parsed = parseWords(words);
  const error = refused ? (parsed.error ?? (parsed.words.length === 0 ? WORDS_MISSING : null)) : null;
  const change = (next: string) => {
    setRefused(false);
    setWords(next);
  };
  const offered = suggestions?.words ?? [];

  return (
    <StartCard step={step} title={WORDS_Q} headingRef={headingRef}>
      <WordsBox value={words} error={error} disabled={busy} onChange={change} />
      <div className="word-count-row">
        <label>
          {WORD_COUNT_Q}
          <select
            aria-label={WORD_COUNT_Q}
            value={choice}
            disabled={busy || loading}
            onChange={(e) => {
              setCountError(null);
              setChoice(e.target.value);
            }}
          >
            {COUNT_PRESETS.map((n) => (
              <option key={n} value={n}>
                {n} 個
              </option>
            ))}
            <option value={WORD_COUNT_CUSTOM}>{WORD_COUNT_CUSTOM}</option>
          </select>
        </label>
        {choice === WORD_COUNT_CUSTOM && (
          <label>
            {WORD_COUNT_LABEL}
            <input
              type="number"
              aria-label={WORD_COUNT_LABEL}
              min={1}
              max={30}
              value={customCount}
              disabled={busy || loading}
              onChange={(e) => {
                setCountError(null);
                setCustomCount(e.target.value);
              }}
            />
          </label>
        )}
      </div>
      <p className="field-hint">{WORD_COUNT_HINT}</p>
      <ErrorText message={countError} />
      <div className="start-go">
        <button type="button" className="secondary-button" disabled={busy || loading} onClick={askCount}>
          {SUGGEST_WORDS}
        </button>
        <ExampleSearchButton
          disabled={busy || finder.loading}
          onClick={() => {
            if (parsed.error || parsed.words.length === 0) setRefused(true);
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
        <>
          <ul className="start-words" aria-label={SUGGEST_LIST}>
            {offered.map((s) => (
              <li key={s.word}>
                <label className="start-word">
                  <input
                    type="checkbox"
                    aria-label={s.word}
                    checked={hasWord(words, s.word)}
                    disabled={busy}
                    onChange={(e) => change(e.target.checked ? addWord(words, s.word) : removeWord(words, s.word))}
                  />
                  <span>
                    <span className="start-option-title">{s.word}</span>
                    {s.level !== null && <span className="start-option-tag">{wordLevel(s.level)}</span>}
                    <span className="start-word-sentence" lang="en">
                      {s.sentence}
                    </span>
                    <span className="start-option-hint">{s.reason_zh}</span>
                  </span>
                </label>
              </li>
            ))}
          </ul>
          <div className="start-quiet">
            <button
              type="button"
              className="text-link is-plain"
              disabled={busy}
              onClick={() => change(offered.reduce((text, s) => addWord(text, s.word), words))}
            >
              {SUGGEST_ALL}
            </button>
          </div>
        </>
      )}
      <RealExamples subject={{ words: parsed.words }} disabled={busy} {...finder} />
      <div className="start-go">
        <button
          type="button"
          className="primary-button"
          disabled={busy}
          onClick={() => {
            if (parsed.error || parsed.words.length === 0) setRefused(true);
            else onDone();
          }}
        >
          {WORDS_DONE}
        </button>
      </div>
      {quiet}
    </StartCard>
  );
}
