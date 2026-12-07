import { useId } from "react";
import type { CommunityShareName } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { ANONYMOUS_NAME } from "./labels";

/** The longest 姓氏 (the server's rule, `SURNAME_MAX`). */
export const SURNAME_MAX = 10;

/**
 * 「名稱要怎麼顯示？」 in both share dialogs: 代號, 匿名, or 「{姓氏}老師」 (issue #281). A teacher
 * without a 姓氏 yet types it here (it is saved to her account when she shares, `saveSurname`);
 * choosing 「王老師」 says that the other teachers will see the name.
 */
export function ShareNameField({
  group,
  name,
  onName,
  surname,
  onSurname,
}: {
  /** The radios' `name` (each dialog has its own). */
  group: string;
  name: CommunityShareName;
  onName: (name: CommunityShareName) => void;
  /** The 姓氏 typed here while the account has none. */
  surname: string;
  onSurname: (surname: string) => void;
}) {
  const { teacher } = useApp();
  const id = useId();
  const saved = teacher?.surname?.trim() ?? "";
  const typed = surname.trim();
  return (
    <fieldset className="com-share-field">
      <legend>名稱要怎麼顯示？</legend>
      <label className="check-row">
        <input type="radio" name={group} checked={name === "code"} onChange={() => onName("code")} />
        代號：顯示你的研究代號（{teacher?.research_id ?? ""}）
      </label>
      <label className="check-row">
        <input type="radio" name={group} checked={name === "anonymous"} onChange={() => onName("anonymous")} />
        匿名：顯示「{ANONYMOUS_NAME}」
      </label>
      <label className="check-row">
        <input type="radio" name={group} checked={name === "surname"} onChange={() => onName("surname")} />
        {saved ? `姓氏：顯示「${saved}老師」` : "姓氏：顯示「○老師」"}
      </label>
      {name === "surname" && !saved && (
        <div className="com-share-surname">
          <label className="field-label" htmlFor={`${id}-surname`}>
            你的姓氏
          </label>
          <input
            id={`${id}-surname`}
            value={surname}
            maxLength={SURNAME_MAX}
            placeholder="例如：王"
            aria-describedby={`${id}-surname-hint`}
            onChange={(e) => onSurname(e.target.value)}
          />
          <p className="field-hint" id={`${id}-surname-hint`}>
            {typed ? `其他老師會看到「${typed.replace(/老師$/, "")}老師」。` : "只要填姓氏，「老師」會自動加上。"}
            會存進你的帳號，之後在帳號選單可以改或清掉。
          </p>
        </div>
      )}
      {name === "surname" && saved && (
        <p className="field-hint">其他老師會看到「{saved}老師」。要改姓氏，請到帳號選單的「修改姓氏」。</p>
      )}
      {/* Issue #313: a named post links to the card of that name; an anonymous one to nothing. */}
      {name === "anonymous" ? (
        <p className="field-hint">匿名分享的作品不會出現在任何名片上。</p>
      ) : (
        <p className="field-hint">
          其他老師可以點這個名字，看到你用同一個名字分享的其他作品。
          {name === "surname" && "「王老師」名片上還會有你在「我的名片」選擇公開的資訊。"}
        </p>
      )}
    </fieldset>
  );
}

/**
 * Before sharing as 「王老師」: saves the 姓氏 typed in the dialog when the account has none.
 * Resolves to an error to show, or null when the share may go ahead.
 */
export async function saveSurnameFirst(
  name: CommunityShareName,
  hasSurname: boolean,
  typed: string,
  setSurname: (surname: string | null) => Promise<string | null>,
): Promise<string | null> {
  if (name !== "surname" || hasSurname) return null;
  if (!typed.trim()) return "請先填姓氏，或選代號、匿名。";
  await setSurname(typed.trim());
  return null;
}
