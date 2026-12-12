import { useId, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ClassDetail, SchoolClass } from "../../api/types";
import { ErrorText, Notice } from "../common";
import { CLASS_PROFILE_MAX_CHARS } from "../../lib/preferences";

/**
 * 班級特性 as it is being written (#396): the text, whether it is open, changed, being saved or
 * saved, and `saveProfile`. The page keeps the leave guard and its 儲存後離開 on these.
 */
export function useClassProfile(classId: number, patchClass: (c: SchoolClass) => void) {
  const [profile, setProfile] = useState("");
  const [profileEditing, setProfileEditing] = useState(false);
  const [profileDirty, setProfileDirty] = useState(false);
  const [profileSaving, setProfileSaving] = useState(false);
  const [profileSaved, setProfileSaved] = useState(false);
  const [profileError, setProfileError] = useState<string | null>(null);

  /** Resolves to an error message, or null when it saved. */
  async function saveProfile(): Promise<string | null> {
    setProfileSaving(true);
    setProfileError(null);
    setProfileSaved(false);
    try {
      const updated = await api.updateClass(classId, { class_profile: profile });
      patchClass(updated);
      setProfile(updated.class_profile);
      setProfileDirty(false);
      setProfileSaved(true);
      setProfileEditing(false);
      return null;
    } catch (err) {
      const message = errorMessage(err);
      setProfileError(message);
      return message;
    } finally {
      setProfileSaving(false);
    }
  }

  return {
    profile,
    setProfile,
    profileEditing,
    setProfileEditing,
    profileDirty,
    setProfileDirty,
    profileSaving,
    profileSaved,
    setProfileSaved,
    profileError,
    saveProfile,
  };
}

export type ClassProfileState = ReturnType<typeof useClassProfile>;

/** 班級特性 (班級頁): what Manna reads about this class whenever it helps, written and saved here. */
export function ClassProfile({ detail, state }: { detail: ClassDetail; state: ClassProfileState }) {
  const ids = useId();
  const {
    profile,
    setProfile,
    profileEditing,
    setProfileEditing,
    profileDirty,
    setProfileDirty,
    profileSaving,
    profileSaved,
    setProfileSaved,
    profileError,
    saveProfile,
  } = state;
  return (
    <section className="section" aria-labelledby="class-profile-heading">
      <div className="head-row">
        <h2 id="class-profile-heading">班級特性</h2>
        {!profileEditing && (
          <button type="button" className="text-link is-plain" onClick={() => setProfileEditing(true)}>
            {detail.class_profile ? "修改" : "寫一點"}
          </button>
        )}
      </div>
      {profileEditing ? (
        <>
          <label className="field-label" htmlFor={`${ids}-profile`}>
            這個班級的特性
          </label>
          <textarea
            id={`${ids}-profile`}
            rows={3}
            value={profile}
            maxLength={CLASS_PROFILE_MAX_CHARS}
            disabled={profileSaving}
            placeholder="例如：普通班 34 人，程度落差大；多數學生不太敢開口，倒裝句常把助動詞放錯位置。"
            onChange={(e) => {
              setProfile(e.target.value);
              setProfileDirty(true);
              setProfileSaved(false);
            }}
          />
          <p className="field-hint">
            在這個班級備課時，Manna 的每次協助都會參考這段。不要寫學生姓名或個人資料。（
            {profile.length.toLocaleString()} / {CLASS_PROFILE_MAX_CHARS.toLocaleString()} 字）
          </p>
          <div className="button-row">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void saveProfile()}
              disabled={profileSaving || !profileDirty}
            >
              {profileSaving ? "儲存中…" : "儲存班級特性"}
            </button>
            <button
              type="button"
              className="text-link is-plain"
              disabled={profileSaving}
              onClick={() => {
                setProfile(detail.class_profile);
                setProfileDirty(false);
                setProfileEditing(false);
              }}
            >
              取消
            </button>
          </div>
        </>
      ) : (
        <>
          <p className={detail.class_profile ? "lead" : "empty-line"}>
            {detail.class_profile || "還沒有寫。幾句話就夠，例如人數、程度落差、討論時的樣子。"}
          </p>
          <p className="quiet-note">在這個班級備課時，Manna 的每次協助都會參考這段。</p>
        </>
      )}
      {profileSaved && <Notice tone="success">已儲存班級特性。</Notice>}
      <ErrorText message={profileError} />
    </section>
  );
}
