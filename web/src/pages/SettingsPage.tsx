import { useEffect, useState, type ReactElement } from "react";
import { Link, useLocation } from "react-router";
import { ErrorText } from "../components/common";
import { AboutYouForm } from "../components/settings/AboutYouForm";
import { AvatarPicker } from "../components/avatar/AvatarPicker";
import { KeywordsEditor } from "../components/settings/KeywordsEditor";
import { MyCardEditor } from "../components/community/MyCardEditor";
import { TeacherCardHeader } from "../components/community/TeacherCardView";
import { api, errorMessage } from "../api/client";
import type { Avatar as AvatarData, SetupState, TeacherCardProfile } from "../api/types";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

export function SettingsPage(): ReactElement {
  const { teacher, communityEnabled } = useApp();
  const location = useLocation();
  useDocumentTitle("個人設定");
  const [setup, setSetup] = useState<SetupState | null>(null);
  const [restored, setRestored] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  // The live card the editor reports; null until it has loaded, so the preview stays empty.
  const [profile, setProfile] = useState<TeacherCardProfile | null>(null);
  const [cardRevision, setCardRevision] = useState(0);

  // Load the checklist state once; on error the whole section stays hidden (it is only informational).
  useEffect(() => {
    let alive = true;
    api.setup()
      .then((next) => {
        if (alive) setSetup(next);
      })
      .catch(() => {
        // Ignore on purpose.
      });
    return () => {
      alive = false;
    };
  }, []);

  // Deep links from the home checklist land here with a hash, e.g. /settings#keywords.
  useEffect(() => {
    const id = location.hash.slice(1);
    if (!id) return;
    // Optional call: not every environment (an old browser, the test DOM) has it.
    document.getElementById(id)?.scrollIntoView?.();
  }, [location.hash]);

  const restore = () => {
    api.setSetupDismissed(false)
      .then(() => {
        // Keep the loaded state as it is so the confirmation stays visible
        // instead of the section flipping back to the default wording.
        setRestored(true);
        setRestoreError(null);
      })
      .catch((err) => setRestoreError(errorMessage(err)));
  };

  const publicName = teacher?.public_name?.trim() ?? "";
  // The avatar she picked for herself; the preview shows it exactly as her card does.
  const own: AvatarData | null = teacher?.avatar_image
    ? { image: teacher.avatar_image }
    : teacher?.avatar_preset
      ? { preset: teacher.avatar_preset }
      : null;

  return (
    <section className="settings-page" aria-labelledby="settings-title">
      <h1 id="settings-title">個人設定</h1>
      <p className="field-hint">你的個人資料、關鍵字和備課偏好都在這裡。</p>

      {communityEnabled && (
        <section className="settings-preview" aria-labelledby="settings-preview-title">
          <h2 id="settings-preview-title">你的名片</h2>
          <p className="field-hint">其他老師點你的名字時看到的樣子（匿名分享不會顯示）。</p>
          <TeacherCardHeader
            level={3}
            name={publicName || "（還沒有公開名稱）"}
            avatar={own}
            avatarSource={{ kind: "me" }}
            profile={profile}
          />
          {!publicName && (
            <p className="field-hint">填了公開名稱之後，其他老師才看得到你的名片。</p>
          )}
        </section>
      )}

      <section className="settings-section" id="about" aria-labelledby="settings-about-title">
        <h2 id="settings-about-title">個人資料</h2>
        <AboutYouForm />
      </section>

      <section className="settings-section" id="avatar" aria-labelledby="settings-avatar-title">
        <h2 id="settings-avatar-title">大頭貼</h2>
        <AvatarPicker
          name={teacher?.public_name?.trim() || teacher?.display_name?.trim() || teacher?.research_id || ""}
        />
      </section>

      <section className="settings-section" id="keywords" aria-labelledby="settings-keywords-title">
        <h2 id="settings-keywords-title">我的關鍵字</h2>
        <p className="field-hint">只有你自己看得到；可以在下面「名片上的資訊」選擇要不要放上名片。</p>
        {/* The card form lists the keywords to put on the card: read it again after a change. */}
        <KeywordsEditor onChange={() => setCardRevision((n) => n + 1)} />
      </section>

      {communityEnabled && (
        <section className="settings-section" id="card" aria-labelledby="settings-card-title">
          <h2 id="settings-card-title">名片上的資訊</h2>
          <p className="field-hint">每一項都要勾選「放上名片」才會顯示，預設都不公開。</p>
          <MyCardEditor key={cardRevision} preview={false} onPreview={setProfile} />
        </section>
      )}

      <section className="settings-section" id="preferences" aria-labelledby="settings-preferences-title">
        <h2 id="settings-preferences-title">備課偏好與學習單設計習慣</h2>
        <p className="field-hint">Manna 依這些調整建議的方式和長度。</p>
        <Link to="/preferences">我的備課偏好與學習單設計習慣</Link>
      </section>

      {setup !== null && (
        <section className="settings-section" id="checklist" aria-labelledby="settings-checklist-title">
          <h2 id="settings-checklist-title">首頁的完成設定</h2>
          {setup.dismissed && restored ? (
            <p className="field-hint" role="status">
              首頁會再顯示「完成設定」。
            </p>
          ) : setup.dismissed ? (
            <>
              <p className="field-hint">你已經把首頁的「完成設定」收起來了。</p>
              <button type="button" className="secondary-button" onClick={restore}>
                在首頁再顯示
              </button>
              <ErrorText message={restoreError} />
            </>
          ) : (
            <p className="field-hint">首頁會列出還沒設定的項目，全部完成就不再顯示。</p>
          )}
        </section>
      )}
    </section>
  );
}
