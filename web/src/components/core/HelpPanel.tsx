import { useEffect, useId, useRef } from "react";
import type {
  AiContextItem,
  AiResult,
  AssistLevel,
  CoreAssistOutput,
  CoreExampleForUnit,
  CoreQuestion,
  Thumbs,
} from "../../api/types";
import { ASSIST_LEVEL_LABELS, HELP_LEVELS, HELP_NO_IDEA_NOTE, UNIT_TYPE_LABELS } from "../../lib/core";
import { AiContextPanel } from "../AiContextPanel";
import { AiStatusMessage, AiUnavailableNote, ErrorText } from "../common";

export interface HelpEntry {
  level: AssistLevel;
  result: AiResult<CoreAssistOutput>;
  shownAt: number;
  decision?: "answer" | "skip";
  thumbs?: Thumbs;
  decisionError?: string | null;
}

export interface HelpState {
  entries: HelpEntry[];
  loading: boolean;
  error: string | null;
  example?: CoreExampleForUnit;
  exampleLoading?: boolean;
  exampleError?: string | null;
  /** True when a cached example was dropped because the unit type changed. */
  exampleStale?: boolean;
}

interface HelpPanelProps {
  question: CoreQuestion | null;
  focusLabel: string;
  help: HelpState | undefined;
  aiEnabled: boolean;
  onContinue: (level: AssistLevel) => void;
  onDecision: (entryIndex: number, decision: "answer" | "skip") => void;
  onThumbs: (entryIndex: number, thumbs: Thumbs) => void;
  onClose: () => void;
  onShowExample: () => void;
}

/** Rating icon for the 有幫助／沒有幫助 buttons (their names come from aria-label). */
function ThumbIcon({ down = false }: { down?: boolean }) {
  return (
    <svg
      className="icon"
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={down ? { transform: "rotate(180deg)" } : undefined}
    >
      <path d="M6.5 9v8h-2a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zm0 0 3-5.5c1.2 0 2.1 1 1.9 2.2L11 8h4a1.5 1.5 0 0 1 1.5 1.8l-1.1 5.6A2 2 0 0 1 13.4 17H6.5" />
    </svg>
  );
}

/** Labels of `now` that are new or changed since `before` (null before: nothing is "updated"). */
function changedLabels(
  before: AiContextItem[] | null | undefined,
  now: AiContextItem[] | null | undefined,
): string[] {
  if (!Array.isArray(before)) return [];
  const nowList = Array.isArray(now) ? now : [];
  return nowList
    .filter((item) => {
      const prev = before.find((other) => other.label === item.label);
      return !prev || prev.preview !== item.preview;
    })
    .map((item) => item.label);
}

export function HelpPanel({
  question,
  focusLabel,
  help,
  aiEnabled,
  onContinue,
  onDecision,
  onThumbs,
  onClose,
  onShowExample,
}: HelpPanelProps) {
  const hintId = useId();
  const entryCount = help?.entries?.length ?? 0;
  const prevCount = useRef(entryCount);
  const newestRef = useRef<HTMLElement | null>(null);
  const panelRef = useRef<HTMLElement | null>(null);
  const exampleRef = useRef<HTMLElement | null>(null);
  const exampleButtonRef = useRef<HTMLButtonElement>(null);
  const hasExample = !!help?.example;
  const hadExample = useRef(hasExample);
  const exampleError = help?.exampleError ?? null;
  const hadExampleError = useRef(exampleError);

  // The 繼續／再試一次 button disappears while loading, so keyboard focus would fall to the
  // page. Move it to the newest entry when a layer was appended and focus was lost or already
  // inside the panel — never take it from the teacher (e.g. while typing in the answer box).
  useEffect(() => {
    const active = document.activeElement;
    const focusLost = active === null || active === document.body;
    if (entryCount > prevCount.current && (focusLost || panelRef.current?.contains(active))) {
      newestRef.current?.focus();
    }
    prevCount.current = entryCount;
  }, [entryCount]);

  // The example button disappears while the example loads, so keyboard focus would fall to the
  // page. Move it to the example section when the example arrives and focus was lost — never take
  // it otherwise (the entries effect above owns focus for a new layer).
  useEffect(() => {
    const arrived = hasExample && !hadExample.current;
    hadExample.current = hasExample;
    if (!arrived) return;
    const active = document.activeElement;
    if (active === null || active === document.body) exampleRef.current?.focus();
  }, [hasExample]);

  // The example fetch failed: the 「看其他單元的例子」 button is the way out. Move focus to it when the
  // error appears and focus was lost — never take it otherwise.
  useEffect(() => {
    const appeared = !!exampleError && !hadExampleError.current;
    hadExampleError.current = exampleError;
    if (!appeared) return;
    const active = document.activeElement;
    if (active === null || active === document.body) exampleButtonRef.current?.focus();
  }, [exampleError]);

  if (!question) {
    return (
      <aside className="help-panel is-idle" aria-label="需要協助">
        <div className="manna-dialog">
          <div className="manna-avatar star-mascot" aria-hidden="true">
            <span className="star" />
          </div>
          <div>
            <strong>需要協助時再找我</strong>
            <p>按任一題旁的「需要協助」，題意說明與 Manna 的提示會出現在這裡。Manna 不會替你填寫答案。</p>
          </div>
        </div>
      </aside>
    );
  }

  const entries = help?.entries ?? [];
  const last = entries[entries.length - 1];
  const nextLevel =
    last && last.level < HELP_LEVELS && last.result.status === "shown"
      ? ((last.level + 1) as AssistLevel)
      : null;
  // A layer that failed (error/timeout/blocked) is retried, not skipped.
  const failed = !!last && last.result.status !== "shown" && last.result.status !== "disabled";
  const levels = Array.from({ length: HELP_LEVELS }, (_, i) => (i + 1) as AssistLevel);
  const current = last ? last.level : help?.loading ? 1 : 0;
  const shown = entries.filter((entry) => entry.result.status === "shown");
  const latest = shown[shown.length - 1];
  const previous = shown[shown.length - 2];
  const latestContext = latest?.result.context ?? null;
  const updated = changedLabels(previous ? previous.result.context : null, latestContext);
  // The research-team example is not an AI layer, so it is rendered from its own state only.
  const exampleState = help && (help.example || help.exampleLoading || help.exampleError) ? help : null;
  const example = exampleState?.example ?? null;
  const ex = example?.example ?? null;
  // The example is the way out when Manna is off, the example fetch failed, or the AI layer
  // failed: offer the button whenever no example is on screen and none is loading.
  const showExampleButton =
    !help?.example &&
    !help?.exampleLoading &&
    (!aiEnabled || !!help?.exampleError || !!help?.error || (!!last && last.result.status !== "shown"));

  return (
    <aside ref={panelRef} className="help-panel is-open" aria-label="需要協助" aria-live="polite">
      <div className="card-heading">
        <div>
          <p className="eyebrow warm">{focusLabel}</p>
          <h3>
            {question.id} {question.prompt}
          </h3>
        </div>
        <button type="button" className="ghost-button small-button" onClick={onClose}>
          關閉
        </button>
      </div>

      {aiEnabled && (
        <div className="help-steps" role="group" aria-label="協助層級">
          <p className="help-steps-count">
            {current > 0 ? `共 ${HELP_LEVELS} 層，目前第 ${current} 層` : `共 ${HELP_LEVELS} 層`}
          </p>
          <ol className="help-step-list">
            {levels.map((level) => (
              <li
                key={level}
                className={`help-step${level < current ? " is-done" : ""}${
                  level === current ? " is-current" : ""
                }`}
                aria-current={level === current ? "step" : undefined}
              >
                第 {level} 層：{ASSIST_LEVEL_LABELS[level]}
                {level < current && <span className="sr-only">（已看過）</span>}
              </li>
            ))}
          </ol>
          {!help?.loading && nextLevel && (
            <div className="help-continue">
              <button
                type="button"
                className="primary-button"
                aria-describedby={hintId}
                onClick={() => onContinue(nextLevel)}
              >
                繼續：{ASSIST_LEVEL_LABELS[nextLevel]}
              </button>
              <p id={hintId} className="field-hint">要不要看下一層由你決定。</p>
            </div>
          )}
          {!help?.loading && failed && last && (
            <div className="help-continue">
              <button type="button" className="primary-button" onClick={() => onContinue(last.level)}>
                再試一次：{ASSIST_LEVEL_LABELS[last.level]}
              </button>
            </div>
          )}
        </div>
      )}

      <div className="help-explain">
        <span>題意說明</span>
        <p>{question.help}</p>
      </div>

      {shown.length > 0 && <AiContextPanel items={latestContext} updated={updated} />}

      {!aiEnabled && entries.length === 0 && <AiUnavailableNote />}

      {showExampleButton && (
        <div className="help-continue">
          <button type="button" ref={exampleButtonRef} className="secondary-button" onClick={onShowExample}>
            看其他單元的例子
          </button>
        </div>
      )}

      {entries.map((entry, index) => (
        <article
          key={`${entry.level}-${index}`}
          ref={index === entries.length - 1 ? newestRef : undefined}
          tabIndex={-1}
          className="help-entry"
          aria-label={`第 ${entry.level} 層`}
        >
          <div className="help-entry-head">
            <span className="help-level">第 {entry.level} 層</span>
            <strong>{ASSIST_LEVEL_LABELS[entry.level]}</strong>
          </div>
          {entry.result.status === "shown" && entry.result.output ? (
            <>
              <p className="ai-text" data-testid="ai-help-text">
                {entry.result.output.text}
              </p>
              <p className="field-hint">這是提示，不是答案；請用你自己的話寫在這一題的答題欄位。</p>
              {entry.result.interaction_id !== null && (
                <div className="ai-decision">
                  <button
                    type="button"
                    className="decision-button"
                    aria-pressed={entry.decision === "answer"}
                    onClick={() => onDecision(index, "answer")}
                  >
                    回答
                  </button>
                  <button
                    type="button"
                    className="decision-button"
                    aria-pressed={entry.decision === "skip"}
                    onClick={() => onDecision(index, "skip")}
                  >
                    略過
                  </button>
                  <span className="thumbs-label">這個提示有幫助嗎？（選填）</span>
                  <button
                    type="button"
                    className="decision-button thumb"
                    aria-label="有幫助"
                    aria-pressed={entry.thumbs === "up"}
                    onClick={() => onThumbs(index, "up")}
                  >
                    <ThumbIcon />
                  </button>
                  <button
                    type="button"
                    className="decision-button thumb"
                    aria-label="沒有幫助"
                    aria-pressed={entry.thumbs === "down"}
                    onClick={() => onThumbs(index, "down")}
                  >
                    <ThumbIcon down />
                  </button>
                </div>
              )}
              <ErrorText message={entry.decisionError} />
              {entry.level === 2 && <p className="help-no-idea">{HELP_NO_IDEA_NOTE}</p>}
            </>
          ) : (
            <AiStatusMessage status={entry.result.status} message={entry.result.message} />
          )}
        </article>
      ))}

      {exampleState && (
        <section ref={exampleRef} tabIndex={-1} className="help-example" aria-label="其他單元的例子">
          <div className="help-entry-head">
            <span className="help-level">研究團隊提供</span>
            <strong>其他單元的例子</strong>
          </div>
          {exampleState.exampleLoading && <p className="loading-text">正在找例子…</p>}
          <ErrorText message={exampleState.exampleError} />
          {example &&
            (ex ? (
              <>
                <p className="help-example-source">
                  出處：{ex.source_unit}（{ex.textbook ? `${ex.textbook}・` : ""}
                  {UNIT_TYPE_LABELS[ex.unit_type]}）
                </p>
                {ex.big_idea && <p className="help-example-idea">那個單元的重要概念：{ex.big_idea}</p>}
                <blockquote className="help-example-body">{ex.body}</blockquote>
                <p className="field-hint">這是別的單元的寫法，只供參考；請用你自己的話寫這個單元的想法。</p>
              </>
            ) : (
              <p className="field-hint">這一題目前還沒有可以參考的例子。</p>
            ))}
          {example && example.unit_type === null && (
            <p className="field-hint">在頁面上方選這個單元的類型，例子會更接近你的單元。</p>
          )}
        </section>
      )}

      {help?.loading && <p className="loading-text">Manna 思考中…</p>}
      <ErrorText message={help?.error} />

      {aiEnabled && !help?.loading && entries.length === 0 && (
        <div className="help-continue">
          <button type="button" className="secondary-button" onClick={() => onContinue(1)}>
            請 Manna {ASSIST_LEVEL_LABELS[1]}
          </button>
        </div>
      )}
    </aside>
  );
}
