import { useEffect, useState, type ReactElement } from "react";
import { Link, useLocation } from "react-router";
import { ErrorText } from "../components/common";
import { AboutYouForm } from "../components/settings/AboutYouForm";
import { KeywordsEditor } from "../components/settings/KeywordsEditor";
import { api, errorMessage } from "../api/client";
import type { SetupState } from "../api/types";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

export function SettingsPage(): ReactElement {
  const { communityEnabled } = useApp();
  const location = useLocation();
  useDocumentTitle("個人設定");
  const [setup, setSetup] = useState<SetupState | null>(null);
  const [restored, setRestored] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);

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
    document.getElementById(id)?.scrollIntoView();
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

  return (
    <section className="settings-page" aria-labelledby="settings-title">
      <h1 id="settings-title">個人設定</h1>
      <p className="field-hint">你的個人資料、關鍵字和備課偏好都在這裡。</p>

      <section className="settings-section" id="about" aria-labelledby="settings-about-title">
        <h2 id="settings-about-title">個人資料</h2>
        <AboutYouForm />
      </section>

      <section className="settings-section" id="keywords" aria-labelledby="settings-keywords-title">
        <h2 id="settings-keywords-title">我的關鍵字</h2>
        <p className="field-hint">只有你自己看得到；可以在「我的名片」選擇要不要放上名片。</p>
        <KeywordsEditor />
      </section>

      {communityEnabled && (
        <section className="settings-section" id="card" aria-labelledby="settings-card-title">
          <h2 id="settings-card-title">我的名片</h2>
          <p className="field-hint">選擇「王老師」名片上要放哪些資訊，預設都不公開。</p>
          <Link to="/community/my-card">設定我的名片</Link>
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
