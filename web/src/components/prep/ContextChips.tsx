import { useMemo } from "react";
import { api } from "../../api/client";
import type { SchoolClass, WsTemplateSummary } from "../../api/types";
import { useLoad } from "../../lib/useLoad";
import { TemplateSelect } from "../template/TemplateSelect";

/** The teacher's classes in use. A failed load counts as none: a class is optional context. */
export function useActiveClasses(): SchoolClass[] | null {
  const { data, error } = useLoad(api.listClasses);
  return useMemo(
    () => (error !== null ? [] : (data?.filter((c) => c.archived_at === null) ?? null)),
    [data, error],
  );
}

export const NO_CLASS_LABEL = "不指定";

export const CLASS_REMINDER = "你寫過班級特性，但這次沒有選班級，Manna 不會用到。";
export const CLASS_REMINDER_PICK = "選班級";

/**
 * Said while no class is chosen although the teacher has written what a class is like (#635):
 * nothing of it reaches this request. Nothing without such a class.
 */
export function ClassReminder({
  classes,
  classId,
  disabled,
  onPick,
}: {
  classes: SchoolClass[] | null;
  classId: number | null;
  disabled?: boolean;
  onPick: () => void;
}) {
  if (classId !== null || !classes?.some((c) => c.class_profile.trim() !== "")) return null;
  return (
    <p className="quiet-note">
      {CLASS_REMINDER}{" "}
      <button type="button" className="text-link is-plain" disabled={disabled} onClick={onPick}>
        {CLASS_REMINDER_PICK}
      </button>
    </p>
  );
}

/** 「班級：<name> ▾」: a pill holding a select. */
export function ClassChip({
  classes,
  value,
  disabled,
  onChange,
}: {
  classes: Array<Pick<SchoolClass, "id" | "name">>;
  value: number | null;
  disabled?: boolean;
  onChange: (classId: number | null) => void;
}) {
  return (
    <label className="prep-chip-select">
      <span>班級：</span>
      <select
        aria-label="班級"
        value={value === null ? "" : String(value)}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value === "" ? null : Number(e.target.value))}
      >
        <option value="">{NO_CLASS_LABEL}</option>
        {classes.map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
    </label>
  );
}

/** 「照我的版型：<title> ▾」 */
export function TemplateChip({
  id,
  templates,
  value,
  disabled,
  onChange,
}: {
  id: string;
  templates: Pick<WsTemplateSummary, "id" | "title" | "version_no">[];
  value: number | null;
  disabled?: boolean;
  onChange: (templateId: number | null) => void;
}) {
  return (
    <label className="prep-chip-select" htmlFor={id}>
      <span>照我的版型：</span>
      <TemplateSelect id={id} templates={templates} value={value} disabled={disabled} onChange={onChange} />
    </label>
  );
}
