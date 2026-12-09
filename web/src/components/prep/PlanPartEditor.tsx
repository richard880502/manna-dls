import { useEffect, useId, useRef, useState } from "react";
import type {
  ActivityGoal,
  ActivityPlan,
  ActivityStep,
  PlanGoalText,
  PlanPartRef,
  PlanPartValue,
  PlanPrepare,
  PlanReview,
} from "../../api/types/prep";
import type { Bloom } from "../../api/types/worksheet";
import { BLOOM_LABEL } from "../../lib/bloom";
import { PLAN_LIMITS, PLAN_WORDS, planPartLabel, planPartValue } from "../../lib/prep";
import { PlanStepForm } from "./PlanStepForm";

/** 高層次問題的層次：伺服器只收這三個。 */
const QUESTION_LEVELS: Bloom[] = ["analyze", "evaluate", "create"];

/** 卡片上怎麼稱呼一個目標（內容目標 1、語言目標 1；舊規劃沒有 kind，只有 目標 1），以及它是不是語言目標、是不是老師給的。 */
function goalKinds(goals: ActivityGoal[]): Array<{ name: string; language: boolean; teacher: boolean }> {
  const counts: Record<string, number> = {};
  return goals.map((goal) => {
    const kind: string = goal.kind ?? "";
    counts[kind] = (counts[kind] ?? 0) + 1;
    const label = kind === "content" ? "內容目標" : kind === "language" ? "語言目標" : "目標";
    return {
      name: `${label} ${counts[kind]}`,
      language: kind === "language",
      teacher: "from_teacher" in goal && goal.from_teacher === true,
    };
  });
}

export function PlanPartEditor({ plan, target, saving, error, initial, onSave, onCancel }: {
  plan: ActivityPlan;
  target: PlanPartRef;
  saving: boolean;
  /** The server's message after a failed save (shown with role="alert"). */
  error: string | null;
  /** 從這個稿開始（「改一改再存」用 Manna 的建議）；沒有就用卡片上這一部分現在的樣子。 */
  initial?: PlanPartValue;
  onSave: (after: PlanPartValue) => void;
  onCancel: () => void;
}) {
  const form = useRef<HTMLFormElement>(null);
  const [draft, setDraft] = useState<PlanPartValue>(() => initial ?? planPartValue(plan, target));
  useEffect(() => {
    // The part's first field, so a keyboard teacher starts typing right away.
    form.current?.querySelector<HTMLElement>("textarea, input, select")?.focus();
  }, []);

  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Escape from any field closes the editor; 取消 is the button way
    <form
      ref={form}
      className="prep-plan-edit"
      aria-label={`編輯${planPartLabel(plan, target)}`}
      onSubmit={(event) => {
        event.preventDefault();
        onSave(draft);
      }}
      onKeyDown={(event) => {
        // Esc 在注音選字單開著時只關選字單：這時不要把打了一半的稿丟掉。
        if (event.key === "Escape" && !event.nativeEvent.isComposing) onCancel();
      }}
    >
      {target.part === "goals" && (
        <GoalsForm goals={plan.goals} value={draft as PlanGoalText[]} disabled={saving} onChange={setDraft} />
      )}
      {target.part === "prepare" && (
        <PrepareForm value={draft as PlanPrepare} disabled={saving} onChange={setDraft} />
      )}
      {target.part === "step" && (
        <PlanStepForm
          value={draft as ActivityStep}
          onChange={setDraft}
          disabled={saving}
          name={`第 ${target.index + 1} 步`}
        />
      )}
      {target.part === "review" && (
        <ReviewForm value={draft as PlanReview} disabled={saving} onChange={setDraft} />
      )}
      {error ? (
        <p className="error-text" role="alert">{error}</p>
      ) : null}
      <div className="prep-plan-edit-actions">
        <button type="submit" className="secondary-button" disabled={saving}>
          {saving ? "儲存中…" : "儲存"}
        </button>
        <button type="button" className="text-link is-plain" onClick={onCancel}>取消</button>
      </div>
    </form>
  );
}

/** 學習目標：種類和課綱代碼不變，只改中英文（語言目標多一個和內容目標的關係）。 */
function GoalsForm({ goals, value, disabled, onChange }: {
  goals: ActivityGoal[];
  value: PlanGoalText[];
  disabled: boolean;
  onChange: (next: PlanGoalText[]) => void;
}) {
  const id = useId();
  const kinds = goalKinds(goals);
  return (
    <>
      <p className="field-hint">目標的數量和對應課綱不變，只改文字。</p>
      {value.map((goal, i) => (
        <fieldset className="prep-plan-edit-goal" key={i}>
          <legend>{kinds[i]?.name}</legend>
          <label className="field-label" htmlFor={`${id}-zh-${i}`}>中文</label>
          <textarea
            id={`${id}-zh-${i}`}
            rows={2}
            maxLength={kinds[i]?.teacher ? PLAN_LIMITS.teacherGoal : PLAN_LIMITS.goalZh}
            value={goal.zh}
            disabled={disabled}
            onChange={(event) => onChange(value.map((g, n) => (n === i ? { ...g, zh: event.target.value } : g)))}
          />
          <label className="field-label" htmlFor={`${id}-en-${i}`}>英文</label>
          <textarea
            id={`${id}-en-${i}`}
            rows={2}
            lang="en"
            maxLength={kinds[i]?.teacher ? PLAN_LIMITS.teacherGoal : PLAN_LIMITS.goalEn}
            value={goal.en}
            disabled={disabled}
            onChange={(event) => onChange(value.map((g, n) => (n === i ? { ...g, en: event.target.value } : g)))}
          />
          {kinds[i]?.language && (
            <>
              <label className="field-label" htmlFor={`${id}-relation-${i}`}>和內容目標的關係</label>
              <textarea
                id={`${id}-relation-${i}`}
                rows={2}
                maxLength={PLAN_LIMITS.relation}
                value={goal.relation}
                disabled={disabled}
                onChange={(event) => onChange(value.map((g, n) => (n === i ? { ...g, relation: event.target.value } : g)))}
              />
              <p className="field-hint">寫成「學生要用……，才能……」。</p>
            </>
          )}
        </fieldset>
      ))}
    </>
  );
}

/** 課前準備：背景連結、關鍵字彙、教材與教具、高層次問題（卡片的順序）。 */
function PrepareForm({ value, disabled, onChange }: {
  value: PlanPrepare;
  disabled: boolean;
  onChange: (next: PlanPrepare) => void;
}) {
  const id = useId();
  const inputs = useRef<Array<HTMLInputElement | null>>([]);
  const [focusRow, setFocusRow] = useState<{ row: number } | null>(null);
  useEffect(() => {
    if (focusRow === null) return;
    inputs.current[focusRow.row]?.focus();
  }, [focusRow]);

  const words = value.key_vocabulary;
  const materials = value.materials;
  const questions = value.higher_order_questions;

  return (
    <>
      <label className="field-label" htmlFor={`${id}-background`}>{PLAN_WORDS.background}</label>
      <textarea
        id={`${id}-background`}
        rows={2}
        maxLength={PLAN_LIMITS.background}
        value={value.background}
        disabled={disabled}
        onChange={(event) => onChange({ ...value, background: event.target.value })}
      />

      <fieldset className="prep-plan-edit-rows">
        <legend className="field-label">{PLAN_WORDS.keyVocabulary}</legend>
        {words.map((w, i) => (
          <div className="prep-plan-edit-row" key={i}>
            <input
              ref={(el) => { inputs.current[i] = el; }}
              lang="en"
              maxLength={PLAN_LIMITS.keyWord}
              value={w.word}
              disabled={disabled}
              aria-label={`關鍵字彙 ${i + 1}`}
              onChange={(event) => onChange({ ...value, key_vocabulary: words.map((x, n) => (n === i ? { ...x, word: event.target.value } : x)) })}
            />
            <input
              maxLength={PLAN_LIMITS.keyWordZh}
              value={w.zh}
              disabled={disabled}
              aria-label={`關鍵字彙 ${i + 1} 的中文`}
              onChange={(event) => onChange({ ...value, key_vocabulary: words.map((x, n) => (n === i ? { ...x, zh: event.target.value } : x)) })}
            />
            <button
              type="button"
              className="text-link is-plain"
              disabled={disabled}
              aria-label={`刪除關鍵字彙 ${i + 1}`}
              onClick={() => onChange({ ...value, key_vocabulary: words.filter((_, n) => n !== i) })}
            >刪除</button>
          </div>
        ))}
        {words.length < PLAN_LIMITS.keyWordsMax && (
          <button
            type="button"
            className="text-link is-plain"
            disabled={disabled}
            onClick={() => {
              onChange({ ...value, key_vocabulary: [...words, { word: "", zh: "" }] });
              setFocusRow({ row: words.length });
            }}
          >新增字彙</button>
        )}
      </fieldset>

      <fieldset className="prep-plan-edit-rows">
        <legend className="field-label">{PLAN_WORDS.materials}</legend>
        {materials.map((m, i) => (
          <div className="prep-plan-edit-row is-single" key={i}>
            <input
              maxLength={PLAN_LIMITS.material}
              value={m}
              disabled={disabled}
              aria-label={`教材與教具 ${i + 1}`}
              onChange={(event) => onChange({ ...value, materials: materials.map((x, n) => (n === i ? event.target.value : x)) })}
            />
            <button
              type="button"
              className="text-link is-plain"
              disabled={disabled}
              aria-label={`刪除教材與教具 ${i + 1}`}
              onClick={() => onChange({ ...value, materials: materials.filter((_, n) => n !== i) })}
            >刪除</button>
          </div>
        ))}
        {materials.length < PLAN_LIMITS.materialsMax && (
          <button
            type="button"
            className="text-link is-plain"
            disabled={disabled}
            onClick={() => onChange({ ...value, materials: [...materials, ""] })}
          >新增一項</button>
        )}
      </fieldset>

      <fieldset className="prep-plan-edit-rows">
        <legend className="field-label">{PLAN_WORDS.questions}</legend>
        {questions.map((q, i) => (
          <div className="prep-plan-edit-row" key={i}>
            <textarea
              rows={2}
              lang="en"
              maxLength={PLAN_LIMITS.question}
              value={q.question}
              disabled={disabled}
              aria-label={`高層次問題 ${i + 1}`}
              onChange={(event) => onChange({ ...value, higher_order_questions: questions.map((x, n) => (n === i ? { ...x, question: event.target.value } : x)) })}
            />
            <select
              value={q.bloom}
              disabled={disabled}
              aria-label={`高層次問題 ${i + 1} 的層次`}
              onChange={(event) => onChange({ ...value, higher_order_questions: questions.map((x, n) => (n === i ? { ...x, bloom: event.target.value as Bloom } : x)) })}
            >
              {QUESTION_LEVELS.map((level) => (
                <option key={level} value={level}>{BLOOM_LABEL[level]}</option>
              ))}
            </select>
            <button
              type="button"
              className="text-link is-plain"
              disabled={disabled}
              aria-label={`刪除高層次問題 ${i + 1}`}
              onClick={() => onChange({ ...value, higher_order_questions: questions.filter((_, n) => n !== i) })}
            >刪除</button>
          </div>
        ))}
        {questions.length < PLAN_LIMITS.questionsMax && (
          <button
            type="button"
            className="text-link is-plain"
            disabled={disabled}
            onClick={() => onChange({ ...value, higher_order_questions: [...questions, { question: "", bloom: "analyze" }] })}
          >新增問題</button>
        )}
      </fieldset>
    </>
  );
}

/** 複習與評量。 */
function ReviewForm({ value, disabled, onChange }: {
  value: PlanReview;
  disabled: boolean;
  onChange: (next: PlanReview) => void;
}) {
  const id = useId();
  return (
    <>
      <label className="field-label" htmlFor={`${id}-review`}>{PLAN_WORDS.review}</label>
      <textarea
        id={`${id}-review`}
        rows={3}
        maxLength={PLAN_LIMITS.review}
        value={value.review}
        disabled={disabled}
        onChange={(event) => onChange({ ...value, review: event.target.value })}
      />
      <label className="field-label" htmlFor={`${id}-assessment`}>{PLAN_WORDS.assessment}</label>
      <textarea
        id={`${id}-assessment`}
        rows={3}
        maxLength={PLAN_LIMITS.review}
        value={value.assessment}
        disabled={disabled}
        onChange={(event) => onChange({ ...value, assessment: event.target.value })}
      />
    </>
  );
}
