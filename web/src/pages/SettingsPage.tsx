import { useEffect, useState, type ReactElement } from "react";
import { Link, useLocation } from "react-router";
import { ErrorText } from "../components/common";
import { cardPath } from "../components/community/OwnerName";
import { KeywordsEditor } from "../components/settings/KeywordsEditor";
import { ProfileForm } from "../components/settings/ProfileForm";
import { useMyCard } from "../components/settings/myCard";
import { api, errorMessage } from "../api/client";
import type { MyCard, SetupState } from "../api/types";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

/** Old links (the home checklist, the card page, /community/my-card) still say #card. */
const OLD_ANCHORS: Record<string, string> = { card: "about" };

/**
 * 個人設定 (issue #317): settings only, each field once and saying who sees it, with one 儲存. Her
 * card is what other teachers see, so it opens from a button instead of sitting on the page.
 */
export function SettingsPage(): ReactElement {
  const { communityEnabled } = useApp();
  const location = useLocation();
  useDocumentTitle("個人設定");
  const [setup, setSetup] = useState<SetupState | null>(null);
  const [restored, setRestored] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const { card, error: cardError, reload: reloadCard, setCard, keywords } = useMyCard(communityEnabled);
  // Something typed in 個人資料 and not saved yet: her card does not show it.
  const [dirty, setDirty] = useState(false);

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
    const hash = location.hash.slice(1);
    if (!hash) return;
    // Optional call: not every environment (an old browser, the test DOM) has it.
    document.getElementById(OLD_ANCHORS[hash] ?? hash)?.scrollIntoView?.();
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
      <p className="field-hint">你的個人資料、關鍵字和備課偏好都在這裡，每一項都寫著誰看得到。</p>
      {communityEnabled && <CardButton card={card} dirty={dirty} />}

      <section className="settings-section" id="about" aria-labelledby="settings-about-title">
        <h2 id="settings-about-title">個人資料</h2>
        <ProfileForm card={card} cardError={cardError} onCard={setCard} onDirtyChange={setDirty} />
      </section>

      <section className="settings-section" id="keywords" aria-labelledby="settings-keywords-title">
        <h2 id="settings-keywords-title">我的關鍵字</h2>
        <p className="field-hint">
          {communityEnabled
            ? "只有你看得到；勾選「放上名片」的關鍵字，其他老師會在你的名片上看到。新增、移除和勾選都會直接儲存。"
            : "只有你看得到。新增、移除都會直接儲存。"}
        </p>
        <KeywordsEditor
          // A keyword added or removed changes the card's list, so read the card again.
          onChange={reloadCard}
          card={keywords}
        />
      </section>

      <section className="settings-section" id="preferences" aria-labelledby="settings-preferences-title">
        <h2 id="settings-preferences-title">備課偏好與學習單設計習慣</h2>
        <p className="field-hint">只有你看得到。Manna 依這些調整建議的方式和長度。</p>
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

/**
 * 「看看其他老師看到的名片」: her own card page, exactly as other teachers open it from her name. It
 * shows what is saved, so it says so while 個人資料 has unsaved changes.
 */
function CardButton({ card, dirty }: { card: MyCard | null; dirty: boolean }): ReactElement {
  const { teacher } = useApp();
  const publicName = teacher?.public_name?.trim() ?? "";
  const label = "看看其他老師看到的名片";
  return (
    <div className="settings-card-link">
      {publicName && card ? (
        <Link className="secondary-button" to={cardPath(card.card_key)}>
          {label}
        </Link>
      ) : (
        <button type="button" className="secondary-button" disabled>
          {label}
        </button>
      )}
      {!publicName ? (
        <p className="field-hint">填了公開名稱，其他老師才看得到你的名片。</p>
      ) : dirty ? (
        <p className="field-hint" role="status">
          先儲存，名片才會更新。
        </p>
      ) : null}
    </div>
  );
}
