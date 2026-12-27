import { useEffect, useRef, useState, type ReactElement } from "react";
import { Link, useLocation } from "react-router";
import { ErrorText } from "../components/common";
import { ResearchConsentSection } from "../components/consent/ResearchConsentSection";
import { KeywordsEditor } from "../components/settings/KeywordsEditor";
import { ProfileCard, type ProfileFields } from "../components/settings/ProfileCard";
import { ProfileForm } from "../components/settings/ProfileForm";
import { useMyCard } from "../components/settings/myCard";
import { api, errorMessage } from "../api/client";
import { useApp } from "../context/AppContext";
import { useCurrentSection } from "../lib/useCurrentSection";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";
import { PreferencesPanel } from "./PreferencesPage";

/** Old links (the home checklist, the card page, /community/my-card) still say #card. */
const OLD_ANCHORS: Record<string, string> = { card: "about" };

/** The fields the card's next steps lead to. One 個人設定 per page, so fixed ids are safe. */
const FIELDS: ProfileFields = {
  publicName: "profile-public-name",
  intro: "profile-intro",
  keyword: "profile-new-keyword",
};

/**
 * 個人設定 (#317, #339, #341, #597) has two tabs: 個人檔案 (her card as other teachers see it, the
 * profile rows one per field each saying who sees it with one 儲存 that shows only once something
 * changed, her keywords as chips, and the home checklist) and 備課偏好 (P2–P5 and the design habits,
 * formerly /preferences).
 */
export function SettingsPage({ tab = "profile" }: { tab?: "profile" | "preferences" }): ReactElement {
  useDocumentTitle(tab === "preferences" ? "我的備課偏好" : "個人設定");
  return (
    <section className="settings-page" aria-labelledby="settings-title">
      <h1 id="settings-title">個人設定</h1>
      <nav className="settings-pages" aria-label="個人設定的分頁">
        <Link to="/settings" aria-current={tab === "profile" ? "page" : undefined}>
          個人檔案
        </Link>
        <Link to="/settings/preferences" aria-current={tab === "preferences" ? "page" : undefined}>
          備課偏好
        </Link>
      </nav>
      {tab === "preferences" ? <PreferencesPanel /> : <ProfileTab />}
    </section>
  );
}

function ProfileTab(): ReactElement {
  const { communityEnabled } = useApp();
  const location = useLocation();
  // Load the checklist state once; on error the whole section stays hidden (it is only informational).
  const setup = useLoad(api.setup, undefined, { optional: true }).data;
  const research = useLoad(api.myResearchConsent, undefined, { optional: true });
  // Nothing to say until a 研究說明 is published; an answer she gave stays visible either way.
  const consent = research.data && (research.data.statement || research.data.status !== "pending") ? research.data : null;
  const [restored, setRestored] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const { card, error: cardError, reload: reloadCard, setCard, keywords } = useMyCard(communityEnabled);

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

  const jumps: [string, string][] = [
    ["about", "個人檔案"],
    ["keywords", "我的關鍵字"],
  ];
  if (consent) jumps.push(["research", "研究資料使用"]);
  if (setup !== null) jumps.push(["checklist", "首頁的完成設定"]);
  const [current, choose] = useCurrentSection(jumps.map(([id]) => id));
  const tabsRef = useRef<HTMLElement>(null);

  // On a narrow screen the tabs scroll sideways: keep the current one in view as it changes.
  useEffect(() => {
    const tabs = tabsRef.current;
    const tab = tabs?.querySelector<HTMLElement>('[aria-current="location"]');
    if (!tabs || !tab) return;
    if (tab.offsetLeft < tabs.scrollLeft || tab.offsetLeft + tab.offsetWidth > tabs.scrollLeft + tabs.clientWidth) {
      tabs.scrollLeft = tab.offsetLeft;
    }
  }, [current]);

  return (
    <>
      {communityEnabled && <ProfileCard card={card} fields={FIELDS} />}

      <nav className="settings-tabs" aria-label="跳到" ref={tabsRef}>
        {jumps.map(([id, label]) => (
          <a
            key={id}
            href={`#${id}`}
            aria-current={current === id ? "location" : undefined}
            onClick={() => choose(id)}
          >
            {label}
          </a>
        ))}
      </nav>

      <section className="settings-section" id="about" aria-labelledby="settings-about-title">
        <h2 id="settings-about-title">個人檔案</h2>
        <ProfileForm
          parts={["names", "card", "years"]}
          card={card}
          cardError={cardError}
          onCard={setCard}
          saveBar
          idPrefix="profile"
        />
      </section>

      <section className="settings-section" id="keywords" aria-labelledby="settings-keywords-title">
        <h2 id="settings-keywords-title">我的關鍵字</h2>
        <p className="field-hint">
          {communityEnabled
            ? "每個關鍵字都可以選誰看得到；選「其他老師」的會放上你的名片。新增、移除和切換都會直接儲存。"
            : "只有你看得到。新增、移除都會直接儲存。"}
        </p>
        <KeywordsEditor
          // A keyword added or removed changes the card's list, so read the card again.
          onChange={reloadCard}
          card={keywords}
          inputId={FIELDS.keyword}
        />
      </section>

      {consent && (
        <section className="settings-section" id="research" aria-labelledby="settings-research-title">
          <h2 id="settings-research-title">研究資料使用</h2>
          <ResearchConsentSection consent={consent} onChange={research.setData} />
        </section>
      )}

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
    </>
  );
}
