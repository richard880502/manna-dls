import { type ReactElement, type ReactNode, useId } from "react";
import { Icon, type IconName } from "../Icon";

/** Who sees an item of 個人檔案: only her, or other teachers too (on her card). */
export type Audience = "me" | "others";

const AUDIENCE_LABEL: Record<Audience, string> = {
  me: "只有我",
  others: "其他老師",
};

const AUDIENCES: readonly Audience[] = ["me", "others"];
const AUDIENCE_ICON: Record<Audience, IconName> = { me: "lock", others: "community" };

/**
 * One row of 個人檔案: the field's name on the left, the field (and its hint) in the middle, and who
 * sees it on the right. On a narrow screen the name and who sees it share the first line.
 */
export function ProfileRow(props: {
  label: string;
  /** id of the input the label names; without it the label is a <span> (for a group of inputs). */
  htmlFor?: string;
  /** id put on the label element (a group uses it with aria-labelledby). */
  labelId?: string;
  /** WhoSees or WhoFixed; left out when the community is off (then the row has no right column). */
  who?: ReactNode;
  hint?: ReactNode;
  hintId?: string;
  children: ReactNode;
}): ReactElement {
  const { label, htmlFor, labelId, who, hint, hintId, children } = props;

  const labelEl = htmlFor ? (
    <label className="profile-row-label" htmlFor={htmlFor} id={labelId}>
      {label}
    </label>
  ) : (
    <span className="profile-row-label" id={labelId}>
      {label}
    </span>
  );

  return (
    <div className={`profile-row${who ? " has-who" : ""}`}>
      {labelEl}
      <div className="profile-row-field">
        {children}
        {hint != null && (
          <p className="field-hint" id={hintId}>
            {hint}
          </p>
        )}
      </div>
      {who != null && <div className="profile-row-who">{who}</div>}
    </div>
  );
}

/**
 * A fixed label, unlike the 誰看得到 switches: who sees an item that she cannot change (稱呼 is
 * hers alone, 公開名稱 is on her card).
 */
export function WhoFixed(props: { who: Audience }): ReactElement {
  const { who } = props;
  return (
    <span className="who-fixed">
      <Icon name={AUDIENCE_ICON[who]} />
      <span className="sr-only">誰看得到：</span>
      {AUDIENCE_LABEL[who]}
      <span className="who-fixed-note">（固定）</span>
    </span>
  );
}

/**
 * 只有我 or 其他老師, as the app's segmented control (native radios, so arrow keys move between
 * them). The group is named after the item, so a screen reader says which one it is for.
 */
export function WhoSees(props: {
  /** The item's name, for screen readers: the group is named 「誰看得到：{what}」. */
  what: string;
  value: Audience;
  onChange: (next: Audience) => void;
  disabled?: boolean;
  /** Icons only (inside a keyword chip); the words stay for screen readers. */
  compact?: boolean;
}): ReactElement {
  const { what, value, onChange, disabled, compact } = props;
  const name = useId();

  return (
    <fieldset className={`segmented who-sees${compact ? " is-compact" : ""}`} disabled={disabled}>
      <legend className="sr-only">誰看得到：{what}</legend>
      {AUDIENCES.map((option) => (
        <label key={option}>
          <input
            type="radio"
            className="overlay-input"
            name={name}
            value={option}
            checked={value === option}
            onChange={() => onChange(option)}
          />
          <span className="segmented-option">
            <Icon name={AUDIENCE_ICON[option]} />
            <span className={compact ? "sr-only" : undefined}>{AUDIENCE_LABEL[option]}</span>
          </span>
        </label>
      ))}
    </fieldset>
  );
}
