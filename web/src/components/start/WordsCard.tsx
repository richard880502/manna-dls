import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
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
  wordLevel,
} from "../../lib/start";
import { addWord, hasWord, parseWords, removeWord } from "../../lib/vocab";
import { ErrorText } from "../common";
import { WordsBox } from "../worksheet/WordFields";
import { StartCard } from "./StartCard";

/**
 * 「請 Manna 從文章挑」. It lives in the guided start, not the card, so an answer that arrives while
 * another card is open is still shown. `key` names the article: an answer about another one is
 * neither shown nor waited for.
 */
export function useWordSuggestions(key: string, keep: (next: WordSuggestions | null) => void) {
  const [asking, setAsking] = useState<string | null>(null);
  const latest = useRef(0);
  const attached = useRef(key);
  useEffect(() => {
    attached.current = key;
  }, [key]);
  async function ask(body: WordSuggestionRequest) {
    const request = ++latest.current;
    setAsking(key);
    keep(null);
    let next: WordSuggestions;
    try {
      const answer = await api.suggestWords(body);
      const failed = answer.status !== "shown";
      next = {
        key,
        words: failed ? [] : answer.words,
        message: answer.message ?? (failed || answer.words.length === 0 ? SUGGEST_FAILED : null),
        failed,
      };
    } catch (err) {
      next = { key, words: [], message: errorMessage(err), failed: true };
    }
    // A later request is left to answer for itself; an answer about an article since changed is dropped.
    if (request !== latest.current) return;
    setAsking(null);
    if (attached.current === key) keep(next);
  }
  return { loading: asking === key, ask };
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
  onSuggest: () => void;
  onDone: () => void;
  quiet: ReactNode;
}) {
  /** 好了 was pressed on what cannot be sent; the message goes when the box changes. */
  const [refused, setRefused] = useState(false);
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
      <div className="start-go">
        <button type="button" className="secondary-button" disabled={busy || loading} onClick={onSuggest}>
          {SUGGEST_WORDS}
        </button>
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
