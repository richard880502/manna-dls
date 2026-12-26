// Drafted with meta-models/Muse-Glimmer-1.5-30B (#687).
import "../../styles/synonymReview.css";
import { useState, useId } from "react";
import type { WsBlock, WsLevel } from "../../api/types";
import { applySynonyms, type Picks } from "../../lib/worksheet/synonyms";

type Relation = "similar" | "opposite";
type SynonymTarget = NonNullable<WsBlock["synonym_review"]>[number];
type SynonymSuggestion = SynonymTarget["similar"][number];

type RowState = {
  similar: string;
  opposite: string;
  customSimilar: string;
  customOpposite: string;
  skipped: boolean;
};

function createEmptyRow(): RowState {
  return { similar: "", opposite: "", customSimilar: "", customOpposite: "", skipped: false };
}

function formatLevel(level: number | null): string {
  return level === null ? "未收錄" : `大考中心第 ${level} 級`;
}

function getCustomError(value: string, otherValue: string, taughtWords: string[]): string | null {
  const trimmed = value.trim().replace(/\s+/g, " ");
  if (trimmed === "") {
    return null;
  }
  if (trimmed.length > 40) {
    return "最多 40 個字元。";
  }
  const tokens = trimmed.split(/\s+/);
  if (tokens.length > 4) {
    return "片語最多 4 個字。";
  }
  const validToken = /^[A-Za-z]+(?:[-'][A-Za-z]+)*$/;
  if (!tokens.every((token) => validToken.test(token))) {
    return "只能輸入英文字母、空格、連字號和撇號。";
  }
  if (taughtWords.includes(trimmed.toLowerCase())) {
    return "請避開這次要教的字。";
  }
  if (otherValue.trim() !== "" && otherValue.trim().replace(/\s+/g, " ").toLowerCase() === trimmed.toLowerCase()) {
    return "相似字與相反字不能相同。";
  }
  return null;
}

export function SynonymReview({
  block,
  levels,
  locked,
  onApply,
  onSkip,
}: {
  block: WsBlock;
  levels: WsLevel[];
  locked: boolean;
  onApply: (next: WsBlock) => void;
  onSkip: () => void;
}) {
  const id = useId();
  const targets: SynonymTarget[] = block.synonym_review ?? [];
  const [rows, setRows] = useState<RowState[]>(() => targets.map(() => createEmptyRow()));
  const taughtWords = targets.map((target) => target.word.toLowerCase());

  function getRowState(index: number): RowState {
    return rows[index] ?? createEmptyRow();
  }

  function updateRow(index: number, updater: (row: RowState) => RowState) {
    setRows((previous) => previous.map((row, rowIndex) => (rowIndex === index ? updater(row) : row)));
  }

  function getEffective(row: RowState, relation: Relation): string {
    if (relation === "similar") {
      return row.similar !== "" ? row.similar : row.customSimilar.trim();
    }
    return row.opposite !== "" ? row.opposite : row.customOpposite.trim();
  }

  function handleToggle(index: number, relation: Relation, word: string) {
    updateRow(index, (row) => {
      if (relation === "similar") {
        return row.similar === word ? { ...row, similar: "" } : { ...row, similar: word, customSimilar: "" };
      }
      return row.opposite === word ? { ...row, opposite: "" } : { ...row, opposite: word, customOpposite: "" };
    });
  }

  function handleCustomChange(index: number, relation: Relation, value: string) {
    updateRow(index, (row) => {
      if (relation === "similar") {
        return { ...row, customSimilar: value, similar: "" };
      }
      return { ...row, customOpposite: value, opposite: "" };
    });
  }

  function handleSkipRow(index: number) {
    updateRow(index, () => ({ ...createEmptyRow(), skipped: true }));
  }

  function handleRestoreRow(index: number) {
    updateRow(index, (row) => ({ ...row, skipped: false }));
  }

  const rowErrors = targets.map((_, index) => {
    const row = getRowState(index);
    return {
      similar: getCustomError(row.customSimilar, getEffective(row, "opposite"), taughtWords),
      opposite: getCustomError(row.customOpposite, getEffective(row, "similar"), taughtWords),
    };
  });

  const hasInvalid = rowErrors.some((error) => error.similar !== null || error.opposite !== null);
  const usableCount = targets.filter((target) => target.similar.length > 0 || target.opposite.length > 0).length;
  const selectedCount = rows.filter((row) => getEffective(row, "similar") || getEffective(row, "opposite")).length;
  const isSubmitDisabled = locked || hasInvalid || selectedCount === 0;

  function handleSubmit(event: { preventDefault: () => void }) {
    event.preventDefault();
    if (isSubmitDisabled) {
      return;
    }
    const picks: Picks = targets.map((target, index) => {
      const row = getRowState(index);
      return {
        word: target.word,
        similar: getEffective(row, "similar").replace(/\s+/g, " "),
        opposite: getEffective(row, "opposite").replace(/\s+/g, " "),
      };
    });
    onApply(applySynonyms(block, levels, picks));
  }

  function renderRelationGroup(
    index: number,
    relation: Relation,
    title: string,
    suggestions: SynonymSuggestion[],
    row: RowState,
    error: string | null,
  ) {
    const baseId = `${id}-${index}-${relation}`;
    const customId = `${baseId}-custom`;

    const errorId = `${baseId}-error`;
    const titleId = `${baseId}-title`;
    const selectedValue = relation === "similar" ? row.similar : row.opposite;
    const customValue = relation === "similar" ? row.customSimilar : row.customOpposite;
    const customLabel = relation === "similar" ? "自填相似字" : "自填相反字";
    return (
      <section className="ws-synonym-group" aria-labelledby={titleId}>
        <h5 id={titleId} className="ws-synonym-group-title">
          {title}
        </h5>
        <div className="ws-synonym-options" role="group" aria-label={title}>
          {suggestions.length === 0 ? <p className="quiet-note">沒有合適的建議</p> : null}
          {suggestions.map((suggestion, optionIndex) => {
            const optionId = `${baseId}-${optionIndex}`;
            return (
              <label key={suggestion.word} className="ws-synonym-option" htmlFor={optionId}>
                <input
                  type="checkbox"
                  id={optionId}
                  checked={selectedValue === suggestion.word}
                  onChange={() => handleToggle(index, relation, suggestion.word)}
                />
                <span className="ws-synonym-option-word" lang="en">
                  {suggestion.word}
                </span>
                <span className="ws-synonym-option-meaning">{suggestion.meaning_zh}</span>
                <span className="ws-synonym-level">{formatLevel(suggestion.level)}</span>
                <span className={suggestion.verified ? "ws-synonym-badge is-verified" : "ws-synonym-badge is-ai"}>
                  {suggestion.verified ? "字典查得到" : "AI 建議，字典查不到"}
                </span>
              </label>
            );
          })}
        </div>
        <div className="ws-synonym-custom">
          <label className="ws-synonym-custom-label" htmlFor={customId}>
            {customLabel}
          </label>
          <input
            type="text"
            id={customId}
            className="ws-synonym-custom-input"
            value={customValue}
            onChange={(event) => handleCustomChange(index, relation, event.target.value.replace(/’/g, "'"))}
            autoComplete="off"
            spellCheck={false}
            aria-label={`${targets[index]?.word} ${customLabel}`}
            aria-describedby={error ? errorId : undefined}
            aria-invalid={error !== null}
          />

          {error === null ? null : (
            <p id={errorId} className="ws-synonym-error" role="alert">
              {error}
            </p>
          )}
        </div>
      </section>
    );
  }

  return (
    <div className="ws-synonym-review" lang="zh-Hant">
      <div className="ws-synonym-intro">
        <h3 className="ws-synonym-title">挑選相似字和相反字</h3>
        <p className="ws-synonym-intro-text">
          每個字各選一個相似字和相反字，也可以自己填。沒選的就不出題，確認前不會印出。
        </p>
        <p className="quiet-note">
          字典來源為{" "}
          <a className="text-link is-plain" href="https://en-word.net/" target="_blank" rel="noreferrer">
            Open English WordNet 2026
          </a>
          （Princeton WordNet 和 Open English Wordnet 團隊，
          <a
            className="text-link is-plain"
            href="https://creativecommons.org/licenses/by/4.0/"
            target="_blank"
            rel="noreferrer"
          >
            CC BY 4.0
          </a>
          ）。
        </p>
        <p className="field-hint">字典只核對兩個字的關係，請對照例句，確認建議符合課文裡的意思。</p>
      </div>
      <form className="ws-synonym-review-form" onSubmit={handleSubmit} noValidate>
        <fieldset className="ws-synonym-fieldset" disabled={locked}>
          <legend className="ws-synonym-legend">同反義建議</legend>
          {targets.length === 0 ? <p className="quiet-note">目前沒有同反義字需要確認</p> : null}
          {targets.length > 0 && usableCount < 2 ? (
            <p className="ws-synonym-warning" role="alert">
              合適的建議太少，這次可能不適合做同反義活動。
            </p>
          ) : null}
          {selectedCount > 0 && selectedCount < 2 ? (
            <p className="ws-synonym-warning" role="alert">
              目前只選了一個字，建議至少選兩個字再加入。
            </p>
          ) : null}
          <p className="field-hint" aria-live="polite">
            已選 {selectedCount} 個字
          </p>
          <div className="ws-synonym-list">
            {targets.map((target, index) => {
              const row = getRowState(index);
              const errorsForRow = rowErrors[index] ?? { similar: null, opposite: null };
              return (
                <article key={target.word} className="ws-synonym-card">
                  <div className="ws-synonym-target">
                    <div className="ws-synonym-target-main">
                      <h4 className="ws-synonym-target-word">{target.word}</h4>
                      <p className="ws-synonym-target-meaning">{target.meaning_zh}</p>
                      <span className="ws-synonym-level">{formatLevel(target.level)}</span>
                    </div>
                    {row.skipped ? (
                      <button
                        type="button"
                        className="secondary-button small-button"
                        onClick={() => handleRestoreRow(index)}
                      >
                        重新選擇
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="secondary-button small-button"
                        onClick={() => handleSkipRow(index)}
                      >
                        略過此字
                      </button>
                    )}
                  </div>
                  {target.context && (
                    <p className="ws-synonym-context" lang="en">
                      {target.context}
                    </p>
                  )}
                  {row.skipped ? (
                    <p className="quiet-note">已略過此字</p>
                  ) : (
                    <div className="ws-synonym-groups">
                      {renderRelationGroup(index, "similar", "相似字", target.similar, row, errorsForRow.similar)}
                      {renderRelationGroup(
                        index,
                        "opposite",
                        "相反字",
                        target.opposite,
                        row,
                        errorsForRow.opposite,
                      )}
                    </div>
                  )}
                </article>
              );
            })}
          </div>
          <div className="ws-synonym-actions">
            <button type="submit" className="primary-button" disabled={isSubmitDisabled}>
              加入勾選的字
            </button>
            <button type="button" className="secondary-button" onClick={onSkip}>
              略過同反義
            </button>
          </div>
        </fieldset>
      </form>
    </div>
  );
}
