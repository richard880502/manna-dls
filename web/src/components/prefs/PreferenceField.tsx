import { useState } from "react";
import type { LegacyExperience, PreferenceAnswers, PreferenceQuestion } from "../../api/types";
import {
  CLASS_PROFILE_MAX_CHARS,
  HARDEST_OTHER_MAX_CHARS,
  MIN_TEACHING_START_YEAR,
  academicYear,
  answerValue,
  experienceYears,
  isTextQuestion,
  teachingYearsError,
  withAnswer,
} from "../../lib/preferences";

const PRIVACY_HINT = "不要寫學生姓名或個人資料。";

const LEGACY_EXPERIENCE_LABELS: Record<LegacyExperience, string> = {
  "0-2": "0–2 年",
  "3-9": "3–9 年",
  "10+": "10 年以上",
};

interface PreferenceFieldProps {
  question: PreferenceQuestion;
  answers: PreferenceAnswers;
  onChange: (next: PreferenceAnswers) => void;
  disabled?: boolean;
  /** 民國學年度 P1 is checked against (the server's when known). */
  currentYear?: number;
  /** Leave out the question's code (「P1」): 個人設定 asks it as an ordinary field. */
  hideId?: boolean;
  /** P1 only: the id of a label outside that names the group, in place of the question (個人檔案's row). */
  labelledBy?: string;
}

/**
 * One survey question (P1–P6): P1's start year and break years, a radio group, a checkbox group
 * (multi; P3's 其它 opens a short text box) or the P6 free-text class profile.
 */
export function PreferenceField({
  question,
  answers,
  onChange,
  disabled = false,
  currentYear,
  hideId = false,
  labelledBy,
}: PreferenceFieldProps) {
  const value = answerValue(answers, question.id);
  const fieldId = `pref-${question.id}`;

  if (question.id === "P1") {
    return (
      <TeachingStartField
        question={question}
        answers={answers}
        onChange={onChange}
        disabled={disabled}
        currentYear={currentYear ?? academicYear()}
        hideId={hideId}
        labelledBy={labelledBy}
      />
    );
  }

  if (isTextQuestion(question)) {
    const text = typeof value === "string" ? value : "";
    // The server's P6 prompt already carries the privacy hint; only add it when it is missing.
    const promptHasHint = question.prompt.includes("不要寫學生姓名");
    return (
      <div className="pref-question">
        <label className="field-label pref-prompt" htmlFor={fieldId}>
          {!hideId && <span className="pref-qid">{question.id}</span>}
          {question.prompt}
        </label>
        <textarea
          id={fieldId}
          rows={3}
          value={text}
          maxLength={CLASS_PROFILE_MAX_CHARS}
          disabled={disabled}
          placeholder="例如：高一普通班，程度落差大；多數學生閱讀可以，但口說比較害羞。"
          onChange={(e) => onChange(withAnswer(answers, question.id, e.target.value))}
        />
        <p className="field-hint">
          {promptHasHint ? "" : PRIVACY_HINT}
          這段文字會成為新單元的預設班級特性，並在 AI 呼叫時自動帶入。（{text.length.toLocaleString()} /{" "}
          {CLASS_PROFILE_MAX_CHARS.toLocaleString()} 字）
        </p>
      </div>
    );
  }

  const selected = Array.isArray(value) ? value : value ? [value] : [];

  function toggle(optionValue: string, checked: boolean) {
    if (question.multi) {
      const next = checked ? [...selected, optionValue] : selected.filter((v) => v !== optionValue);
      onChange(withAnswer(answers, question.id, next));
    } else {
      onChange(withAnswer(answers, question.id, checked ? optionValue : ""));
    }
  }

  return (
    <fieldset className="pref-question" disabled={disabled}>
      <legend className="field-label pref-prompt">
        {!hideId && <span className="pref-qid">{question.id}</span>}
        {question.prompt}
      </legend>
      {question.hint && <p className="field-hint">{question.hint}</p>}
      <div className="pref-options">
        {question.options.map((option) => (
          <label key={option.value} className="pref-option">
            <input
              type={question.multi ? "checkbox" : "radio"}
              name={fieldId}
              value={option.value}
              checked={selected.includes(option.value)}
              onChange={(e) => toggle(option.value, e.target.checked)}
            />
            <span>{option.label}</span>
          </label>
        ))}
      </div>
      {question.id === "P3" && selected.includes("other") && (
        <input
          type="text"
          className="pref-other"
          aria-label="其它：最花時間或困難的步驟"
          value={answers.hardest_other}
          maxLength={HARDEST_OTHER_MAX_CHARS}
          placeholder="寫下是哪個步驟"
          onChange={(e) => onChange({ ...answers, hardest_other: e.target.value })}
        />
      )}
      {question.multi && <p className="field-hint">可複選，也可以都不選。</p>}
    </fieldset>
  );
}

/** P1 (#287): the 民國學年度 the teacher started and the years away since; years of teaching update live. */
function TeachingStartField({
  question,
  answers,
  onChange,
  disabled,
  currentYear,
  hideId,
  labelledBy,
}: Required<Omit<PreferenceFieldProps, "currentYear" | "labelledBy">> & {
  currentYear: number;
  labelledBy: string | undefined;
}) {
  const [touched, setTouched] = useState(false);
  const start = answers.teaching_start_year;
  const years = experienceYears(answers, currentYear);
  const error = teachingYearsError(answers, currentYear);
  const legacy = start === null && answers.experience ? LEGACY_EXPERIENCE_LABELS[answers.experience] : null;
  const startId = "pref-P1-start";
  const breakId = "pref-P1-break";
  const breakNoteId = "pref-P1-break-note";
  // Nothing else to say under the boxes (no error, no years yet, no earlier answer): 選填.
  const optional = !(touched && error) && years === null && !legacy;

  return (
    <fieldset className="pref-question pref-teaching" disabled={disabled} aria-labelledby={labelledBy}>
      {labelledBy === undefined && (
        <legend className="field-label pref-prompt">
          {!hideId && <span className="pref-qid">{question.id}</span>}
          {question.prompt}
        </legend>
      )}
      <div className="pref-teaching-fields">
        <div className="pref-number">
          <label htmlFor={startId}>開始任教的學年度</label>
          <input
            id={startId}
            type="number"
            inputMode="numeric"
            min={MIN_TEACHING_START_YEAR}
            max={currentYear}
            step={1}
            placeholder="例：105"
            value={start ?? ""}
            aria-invalid={touched && error !== null ? true : undefined}
            onBlur={() => setTouched(true)}
            onChange={(e) => onChange(withAnswer(answers, "P1", e.target.value))}
          />
        </div>
        <div className="pref-number">
          <label htmlFor={breakId}>中間離開教職的年數</label>
          <input
            id={breakId}
            type="number"
            inputMode="numeric"
            min={0}
            step={1}
            value={answers.teaching_break_years}
            disabled={start === null}
            aria-describedby={start === null ? breakNoteId : undefined}
            onBlur={() => setTouched(true)}
            onChange={(e) =>
              onChange({ ...answers, teaching_break_years: e.target.value === "" ? 0 : Number(e.target.value) })
            }
          />
          {/* Greyed out until there is a year to count from: say so instead of leaving it to guess. */}
          {start === null && (
            <p id={breakNoteId} className="pref-number-note">
              先填開始任教的學年度。
            </p>
          )}
        </div>
      </div>
      {touched && error ? (
        <p className="error-text" role="alert">
          {error}
        </p>
      ) : years !== null ? (
        <p className="field-hint" role="status">
          目前年資：{years} 年（第一年任教算 0 年，每年 8 月 1 日自動加一年）
        </p>
      ) : legacy ? (
        <p className="field-hint">
          你之前選的是「{legacy}」。請補填開始任教的學年度；補填前，Manna 先沿用這個答案。
        </p>
      ) : null}
      {/* What the boxes take, after what they say now; 選填 only while nothing else is said. */}
      {(question.hint || optional) && (
        <p className="field-hint">{[question.hint, optional ? "選填。" : null].filter(Boolean).join(" ")}</p>
      )}
    </fieldset>
  );
}
