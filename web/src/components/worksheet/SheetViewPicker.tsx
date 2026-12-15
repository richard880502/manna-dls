import { useId } from "react";
import type { WsAudience, WsLevel } from "../../api/types";
import { AUDIENCE_LABEL, levelWithCode, levelsByCode, versionCode } from "../../lib/worksheet";
import { Tabs } from "../Tabs";

const AUDIENCES: readonly WsAudience[] = ["student", "teacher"];

export function SheetAudiencePicker({
  audience,
  onChange,
  label = "學生版或教師版",
}: {
  audience: WsAudience;
  onChange: (audience: WsAudience) => void;
  label?: string;
}) {
  const name = useId();
  return (
    <div className="segmented ws-seg" role="radiogroup" aria-label={label}>
      {AUDIENCES.map((option) => (
        <label key={option}>
          <input className="overlay-input" type="radio" name={name} checked={audience === option} onChange={() => onChange(option)} />
          <span className="segmented-option">{AUDIENCE_LABEL[option]}</span>
        </label>
      ))}
    </div>
  );
}

export function SheetViewPicker({
  levels,
  level,
  onLevel,
  panelId,
  label = "版本程度",
  audience,
  studentOrder = [],
}: {
  levels: readonly WsLevel[];
  level: WsLevel | undefined;
  onLevel: (level: WsLevel) => void;
  panelId: string;
  label?: string;
  audience?: { current: WsAudience; onChange: (audience: WsAudience) => void };
  /** The worksheet's `student_order`: each tab shows the code its student sheet prints. */
  studentOrder?: readonly WsLevel[];
}) {
  return (
    <>
      {audience && <SheetAudiencePicker audience={audience.current} onChange={audience.onChange} />}
      {levels.length > 1 && (
        <Tabs
          label={label}
          tabs={levelsByCode(levels, studentOrder).map((option) => [option, levelWithCode(option, versionCode(levels, option, studentOrder))])}
          current={level}
          panelId={panelId}
          className="ws-tabs"
          tabClassName=""
          onChange={onLevel}
        />
      )}
    </>
  );
}
