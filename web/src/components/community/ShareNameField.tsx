import { useId } from "react";
import type { CommunityShareName } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { ANONYMOUS_NAME } from "./labels";

/** The longest 公開名稱 (the server's rule, `PUBLIC_NAME_MAX`). */
export const PUBLIC_NAME_MAX = 20;

/**
 * What a share starts on: her saved choice when it has one, else her 公開名稱 when she already
 * has one (so the wall is not full of 「一位老師」), else 匿名. She can always pick the other.
 */
export function defaultShareName(saved: CommunityShareName | null | undefined, publicName: string | null | undefined): CommunityShareName {
  if (saved) return saved;
  return publicName?.trim() ? "name" : "anonymous";
}

/**
 * 「名稱要怎麼顯示？」 in both share dialogs: her 公開名稱 (which opens her card) or 「一位老師」. A
 * teacher without a 公開名稱 yet types one here (it is saved to her account when she shares,
 * `savePublicNameFirst`).
 */
export function ShareNameField({
  group,
  name,
  onName,
  publicName,
  onPublicName,
}: {
  /** The radios' `name` (each dialog has its own). */
  group: string;
  name: CommunityShareName;
  onName: (name: CommunityShareName) => void;
  /** The 公開名稱 typed here while the account has none. */
  publicName: string;
  onPublicName: (publicName: string) => void;
}) {
  const { teacher } = useApp();
  const id = useId();
  const saved = teacher?.public_name?.trim() ?? "";
  const typed = publicName.trim();
  return (
    <fieldset className="com-share-field">
      <legend>名稱要怎麼顯示？</legend>
      <label className="check-row">
        <input type="radio" name={group} checked={name === "name"} onChange={() => onName("name")} />
        {saved ? `公開名稱：顯示「${saved}」` : "公開名稱：顯示你設定的名字"}
      </label>
      <label className="check-row">
        <input type="radio" name={group} checked={name === "anonymous"} onChange={() => onName("anonymous")} />
        匿名：顯示「{ANONYMOUS_NAME}」
      </label>
      {name === "name" && !saved && (
        <div className="com-share-surname">
          <label className="field-label" htmlFor={`${id}-public-name`}>
            你的公開名稱
          </label>
          <input
            id={`${id}-public-name`}
            value={publicName}
            maxLength={PUBLIC_NAME_MAX}
            placeholder="例如：小林老師"
            aria-describedby={`${id}-public-name-hint`}
            onChange={(e) => onPublicName(e.target.value)}
          />
          <p className="field-hint" id={`${id}-public-name-hint`}>
            {typed ? `其他老師會看到「${typed}」。` : "其他老師會看到這個名字。"}
            會存進你的帳號，之後在「個人設定」可以改。
          </p>
        </div>
      )}
      {name === "name" && saved && (
        <p className="field-hint">其他老師會看到「{saved}」。要改名字，請到「個人設定」。</p>
      )}
      {/* A named post links to her card; an anonymous one to nothing. */}
      {name === "anonymous" ? (
        <p className="field-hint">匿名分享的作品不會出現在你的名片上，也不會顯示大頭貼。</p>
      ) : (
        <p className="field-hint">其他老師可以點你的名字，看到你的名片和用公開名稱分享的其他作品。</p>
      )}
    </fieldset>
  );
}

/**
 * Before sharing under the 公開名稱: saves the one typed in the dialog when the account has none.
 * Resolves to an error to show, or null when the share may go ahead.
 */
export async function savePublicNameFirst(
  name: CommunityShareName,
  hasPublicName: boolean,
  typed: string,
  setPublicName: (publicName: string | null) => Promise<string | null>,
): Promise<string | null> {
  if (name !== "name" || hasPublicName) return null;
  if (!typed.trim()) return "請先填公開名稱，或選匿名。";
  await setPublicName(typed.trim());
  return null;
}
