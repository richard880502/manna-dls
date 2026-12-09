import { useId } from "react";
import type { ActivityGrouping, ActivityStep, LanguageSkill } from "../../api/types";
import { BLOOM_LABEL, BLOOM_ORDER } from "../../lib/bloom";
import { OPTION_NAMES, PLAN_LIMITS, PLAN_WORDS } from "../../lib/prep";

/** 語言技能的四個選項，伺服器存的順序就是這個順序 */
const SKILLS: LanguageSkill[] = ["聽", "說", "讀", "寫"];

/** 分組select 的選項（「（未填）」另外加在最前面） */
const GROUPINGS: ActivityGrouping[] = ["全班", "兩人一組", "小組", "個人"];

type StepBloom = NonNullable<ActivityStep["bloom"]>[number];
type StepOption = ActivityStep["options"][number];

/** 這個分組最多幾個角色；全班與個人沒有分工 */
function rolesMaxFor(grouping: ActivityGrouping | ""): number {
  if (grouping === "兩人一組") return PLAN_LIMITS.pairRoles;
  if (grouping === "小組") return PLAN_LIMITS.rolesMax;
  return 0;
}

/** 建議腳本的提示：一行一句，最多幾行，每行最多幾字 */
function scriptHint(lines: number): string {
  return `一行一句，最多 ${lines} 行，每行最多 ${PLAN_LIMITS.scriptLine} 字。`;
}

/**
 * 一個教學步驟的編輯表單（#351）：步驟名稱、時間、教學思路、分組與分工、教師巡視、
 * 語言技能、Bloom 層次、鷹架、引起動機的選項一／二／三、建議腳本與卡住了怎麼辦。
 *
 * 完全 controlled：每一次改動都用新的 step 物件呼叫 onChange，不動傳進來的 value。
 * phase 不能改（伺服器保留這一步的 phase，這裡不顯示欄位）；引起動機的選項可以改，
 * 但不能新增或刪除（選項的數目由規劃決定）。
 */
export function PlanStepForm({
  value,
  onChange,
  disabled,
  name,
}: {
  /** The step as `planPartValue` gives it: every field present. */
  value: ActivityStep;
  onChange: (next: ActivityStep) => void;
  disabled: boolean;
  /** The step's name for the fields' accessible names: 「第 2 步」. */
  name: string;
}) {
  const id = useId();
  const roles = value.roles ?? [];
  const skills = value.skills ?? [];
  const bloom = value.bloom ?? [];
  const grouping = value.grouping ?? "";
  const rolesMax = rolesMaxFor(grouping);

  const set = (patch: Partial<ActivityStep>) => onChange({ ...value, ...patch });

  const changeGrouping = (next: ActivityGrouping | "") => {
    // 換到允許較少角色的分組時，只留前面放得下的幾列（伺服器也會丢掉其餘的）
    set({ grouping: next, roles: roles.slice(0, rolesMaxFor(next)) });
  };

  const toggleSkill = (skill: LanguageSkill, on: boolean) => {
    const kept = new Set(skills);
    if (on) kept.add(skill);
    else kept.delete(skill);
    set({ skills: SKILLS.filter((s) => kept.has(s)) });
  };

  const toggleBloom = (level: StepBloom, on: boolean) => {
    const kept = new Set(bloom);
    if (on) kept.add(level);
    else kept.delete(level);
    set({ bloom: BLOOM_ORDER.filter((b) => kept.has(b)) });
  };

  const changeRole = (i: number, patch: Partial<{ role: string; task: string }>) => {
    set({ roles: roles.map((r, j) => (j === i ? { ...r, ...patch } : r)) });
  };

  const changeOption = (i: number, patch: Partial<StepOption>) => {
    set({ options: value.options.map((o, j) => (j === i ? { ...o, ...patch } : o)) });
  };

  return (
    <div className="prep-plan-edit-step">
      <label className="field-label" htmlFor={`${id}-title`}>
        步驟名稱
      </label>
      <input
        id={`${id}-title`}
        type="text"
        value={value.title}
        maxLength={PLAN_LIMITS.stepTitle}
        disabled={disabled}
        onChange={(e) => set({ title: e.target.value })}
      />

      <label className="field-label" htmlFor={`${id}-minutes`}>
        時間（分鐘）
      </label>
      <input
        id={`${id}-minutes`}
        type="number"
        min={PLAN_LIMITS.minutesMin}
        max={PLAN_LIMITS.minutesMax}
        step={1}
        value={value.minutes}
        disabled={disabled}
        onChange={(e) => set({ minutes: Number(e.target.value) })}
      />

      <label className="field-label" htmlFor={`${id}-idea`}>
        教學思路
      </label>
      <textarea
        id={`${id}-idea`}
        rows={3}
        value={value.idea}
        maxLength={PLAN_LIMITS.idea}
        disabled={disabled}
        onChange={(e) => set({ idea: e.target.value })}
      />

      <label className="field-label" htmlFor={`${id}-grouping`}>
        {PLAN_WORDS.grouping}
      </label>
      <select
        id={`${id}-grouping`}
        value={grouping}
        disabled={disabled}
        onChange={(e) => changeGrouping(e.target.value as ActivityGrouping | "")}
      >
        <option value="">（未填）</option>
        {GROUPINGS.map((g) => (
          <option key={g} value={g}>
            {g}
          </option>
        ))}
      </select>

      {rolesMax > 0 && (
        <fieldset className="prep-plan-edit-rows">
          <legend className="field-label">{PLAN_WORDS.roles}</legend>
          {roles.map((r, i) => (
            <div className="prep-plan-edit-row" key={i}>
              <input
                type="text"
                value={r.role}
                maxLength={PLAN_LIMITS.role}
                disabled={disabled}
                aria-label={`角色 ${i + 1}（${name}）`}
                onChange={(e) => changeRole(i, { role: e.target.value })}
              />
              <input
                type="text"
                value={r.task}
                maxLength={PLAN_LIMITS.roleTask}
                disabled={disabled}
                aria-label={`工作 ${i + 1}（${name}）`}
                onChange={(e) => changeRole(i, { task: e.target.value })}
              />
              <button
                type="button"
                className="text-link is-plain"
                disabled={disabled}
                aria-label={`刪除角色 ${i + 1}（${name}）`}
                onClick={() => set({ roles: roles.filter((_, j) => j !== i) })}
              >
                刪除
              </button>
            </div>
          ))}
          {roles.length < rolesMax && (
            <button
              type="button"
              className="text-link is-plain"
              disabled={disabled}
              onClick={() => set({ roles: [...roles, { role: "", task: "" }] })}
            >
              新增角色
            </button>
          )}
        </fieldset>
      )}

      <label className="field-label" htmlFor={`${id}-monitoring`}>
        {PLAN_WORDS.monitoring}
      </label>
      <textarea
        id={`${id}-monitoring`}
        rows={2}
        value={value.monitoring ?? ""}
        maxLength={PLAN_LIMITS.monitoring}
        disabled={disabled}
        onChange={(e) => set({ monitoring: e.target.value })}
      />

      <fieldset className="prep-plan-edit-checks">
        <legend className="field-label">{PLAN_WORDS.skills}</legend>
        {SKILLS.map((skill) => (
          <label key={skill}>
            <input
              type="checkbox"
              checked={skills.includes(skill)}
              disabled={disabled}
              onChange={(e) => toggleSkill(skill, e.target.checked)}
            />
            {skill}
          </label>
        ))}
      </fieldset>

      <fieldset className="prep-plan-edit-checks">
        <legend className="field-label">Bloom 層次</legend>
        {BLOOM_ORDER.map((level) => (
          <label key={level}>
            <input
              type="checkbox"
              checked={bloom.includes(level)}
              disabled={disabled || (!bloom.includes(level) && bloom.length >= PLAN_LIMITS.stepBloomMax)}
              onChange={(e) => toggleBloom(level, e.target.checked)}
            />
            {BLOOM_LABEL[level]}
          </label>
        ))}
        <p className="field-hint">最多選 {PLAN_LIMITS.stepBloomMax} 個。</p>
      </fieldset>

      <label className="field-label" htmlFor={`${id}-scaffolding`}>
        {PLAN_WORDS.scaffolding}
      </label>
      <textarea
        id={`${id}-scaffolding`}
        rows={2}
        value={value.scaffolding ?? ""}
        maxLength={PLAN_LIMITS.scaffolding}
        disabled={disabled}
        onChange={(e) => set({ scaffolding: e.target.value })}
      />

      {value.options.length > 0 &&
        value.options.map((option, i) => (
          <fieldset className="prep-plan-edit-option" key={i}>
            <legend>{OPTION_NAMES[i] ?? `選項${i + 1}`}</legend>
            <label className="field-label" htmlFor={`${id}-option-${i}-title`}>
              名稱
            </label>
            <input
              id={`${id}-option-${i}-title`}
              type="text"
              value={option.title}
              maxLength={PLAN_LIMITS.stepTitle}
              disabled={disabled}
              onChange={(e) => changeOption(i, { title: e.target.value })}
            />
            <label className="field-label" htmlFor={`${id}-option-${i}-minutes`}>
              時間（分鐘）
            </label>
            <input
              id={`${id}-option-${i}-minutes`}
              type="number"
              min={PLAN_LIMITS.minutesMin}
              max={PLAN_LIMITS.minutesMax}
              step={1}
              value={option.minutes}
              disabled={disabled}
              onChange={(e) => changeOption(i, { minutes: Number(e.target.value) })}
            />
            <label className="field-label" htmlFor={`${id}-option-${i}-idea`}>
              說明
            </label>
            <textarea
              id={`${id}-option-${i}-idea`}
              rows={3}
              value={option.idea}
              maxLength={PLAN_LIMITS.idea}
              disabled={disabled}
              onChange={(e) => changeOption(i, { idea: e.target.value })}
            />
            <label className="field-label" htmlFor={`${id}-option-${i}-script`}>
              建議腳本
            </label>
            <textarea
              id={`${id}-option-${i}-script`}
              rows={3}
              lang="en"
              value={option.script.join("\n")}
              disabled={disabled}
              onChange={(e) => changeOption(i, { script: e.target.value.split("\n") })}
            />
            <p className="field-hint">{scriptHint(PLAN_LIMITS.optionScriptLines)}</p>
          </fieldset>
        ))}

      <label className="field-label" htmlFor={`${id}-script`}>
        建議腳本
      </label>
      <textarea
        id={`${id}-script`}
        rows={4}
        lang="en"
        value={value.script.join("\n")}
        disabled={disabled}
        onChange={(e) => set({ script: e.target.value.split("\n") })}
      />
      <p className="field-hint">{scriptHint(PLAN_LIMITS.stepScriptLines)}</p>

      <label className="field-label" htmlFor={`${id}-stuck`}>
        卡住了怎麼辦
      </label>
      <textarea
        id={`${id}-stuck`}
        rows={2}
        value={value.stuck_tip}
        maxLength={PLAN_LIMITS.stuckTip}
        disabled={disabled}
        onChange={(e) => set({ stuck_tip: e.target.value })}
      />
    </div>
  );
}
