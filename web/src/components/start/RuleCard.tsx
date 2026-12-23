import { useState, type ReactNode, type RefObject } from "react";
import { api, errorMessage } from "../../api/client";
import type { PatternRuleRequest } from "../../api/types";
import type { PatternRuleDraft } from "../../lib/longMaterial";
import { ruleError, type Rule } from "../../lib/pattern";
import { RULE_AGAIN, RULE_BUSY, RULE_FAILED, RULE_Q, RULE_SENTENCES, RULE_USE } from "../../lib/start";
import { ErrorText } from "../common";
import { RuleFields } from "../worksheet/PatternFields";
import { StartCard } from "./StartCard";
import { useKeyedAsk } from "./useKeyedAsk";

const NO_RULE: Rule = { form: "", meaning: "", function: "" };

/**
 * The rule after an answer (`next`) to the question `key` about `pattern`. What the teacher wrote
 * about the same pattern stays when Manna fails, and when only the article or the textbook's
 * sentences changed; 「重新整理」 (`replace`) and another pattern take Manna's.
 */
function merged(
  before: PatternRuleDraft | null,
  key: string,
  pattern: string,
  next: { rule: Rule; sentences: string[]; message: string | null; failed: boolean },
  replace: boolean,
): PatternRuleDraft {
  const same = before?.pattern === pattern ? before : null;
  const kept = same !== null && (next.failed || (!replace && same.edited)) ? same : null;
  const { form, meaning, function: use } = kept ?? next.rule;
  return {
    key,
    pattern,
    form,
    meaning,
    function: use,
    edited: kept?.edited ?? false,
    confirmed: false,
    sentences: next.failed && same?.key === key ? same.sentences : next.sentences,
    message: next.message,
    failed: next.failed,
  };
}

/** `/api/pattern-rule` for the question `key`. */
export function usePatternRule(
  key: string,
  keep: (update: (before: PatternRuleDraft | null) => PatternRuleDraft) => void,
) {
  const { loading, run, waitingFor, drop } = useKeyedAsk(key);
  function ask(body: PatternRuleRequest, replace: boolean) {
    return run(
      async () => {
        try {
          const answer = await api.patternRule(body);
          const failed = answer.status !== "shown";
          return {
            rule: failed ? NO_RULE : { form: answer.form, meaning: answer.meaning, function: answer.function },
            sentences: failed ? [] : answer.article_sentences,
            message: answer.message ?? (failed ? RULE_FAILED : null),
            failed,
          };
        } catch (err) {
          return { rule: NO_RULE, sentences: [], message: errorMessage(err), failed: true };
        }
      },
      (next) => keep((before) => merged(before, key, body.pattern, next, replace)),
    );
  }
  return { loading, ask, waitingFor, drop };
}

/** 「句型的規則這樣寫對嗎？」 */
export function RuleCard({
  step,
  headingRef,
  busy,
  rule,
  note,
  loading,
  onEdit,
  onUse,
  onAgain,
  quiet,
}: {
  step: string;
  headingRef: RefObject<HTMLHeadingElement | null>;
  busy: boolean;
  /** The answer to the question asked now (null: none yet). */
  rule: PatternRuleDraft | null;
  /** What to say about the answer (not of a failed one). */
  note: string | null;
  loading: boolean;
  onEdit: (rule: Rule) => void;
  onUse: () => void;
  onAgain: () => void;
  quiet: ReactNode;
}) {
  const [refused, setRefused] = useState(false);
  const error = refused && rule ? ruleError(rule) : null;
  return (
    <StartCard step={step} title={RULE_Q} headingRef={headingRef}>
      {(loading || !rule) && (
        <p className="quiet-note" role="status">
          {RULE_BUSY}
        </p>
      )}
      {rule && (
        <>
          {rule.failed && !loading && <ErrorText message={rule.message} />}
          {!rule.failed && !loading && note && (
            <p className="quiet-note" role="status">
              {note}
            </p>
          )}
          <RuleFields
            value={{ form: rule.form, meaning: rule.meaning, function: rule.function }}
            disabled={busy || loading}
            onChange={onEdit}
          />
          {rule.sentences.length > 0 && (
            <>
              <p className="quiet-note">{RULE_SENTENCES}</p>
              <ul className="pattern-sentences" aria-label={RULE_SENTENCES} lang="en">
                {rule.sentences.map((s) => (
                  <li key={s}>{s}</li>
                ))}
              </ul>
            </>
          )}
          <ErrorText message={error} />
          <div className="start-go">
            <button
              type="button"
              className="primary-button"
              disabled={busy || loading}
              onClick={() => {
                if (ruleError(rule)) setRefused(true);
                else onUse();
              }}
            >
              {RULE_USE}
            </button>
            <button
              type="button"
              className="secondary-button"
              disabled={busy || loading}
              onClick={() => {
                setRefused(false);
                onAgain();
              }}
            >
              {RULE_AGAIN}
            </button>
          </div>
        </>
      )}
      {quiet}
    </StartCard>
  );
}
