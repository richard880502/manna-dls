import { Link } from "react-router";
import { api } from "../api/client";
import { DemoBanner } from "../components/common";
import { GoogleButton } from "../components/GoogleButton";
import { Lupine } from "../components/shell/Lupine";
import { useApp } from "../context/AppContext";
import { CONTACT_EMAIL, CONTACT_PERSON } from "../lib/contact";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";

const ABOUT_GREETING =
  "In Lak'ech Ala K'in! 歡迎你來到蔓娜（Manna）世界。「Manna」 源自聖經，代表無窮資源陪你走一段教學的路；「蔓娜」象徵我們如藤蔓般連結、延伸與共生。";

const ABOUT_POINTS = [
  "在這裡，你可以依據 SIOP 歷程備課，並產生（差異化）學習單。",
  "在這裡，你可以記錄自己的課堂，記下「有好事」或「有問題」的瞬間。",
  "在這裡，你可以反思你的教學，想想自己哪裡很棒、哪裡可以再進步。",
  "在這裡，你可以分享、收藏、交流，見證我們怎麼成為一片星空。",
];

/** `/about`: no sign-in needed; what the site is, for a teacher who comes for the first time (#547). */
export function AboutPage() {
  useDocumentTitle("關於蔓娜");
  const { token, teacher } = useApp();
  const { data: auth, loading } = useLoad(api.authConfig);
  const signedIn = Boolean(token && teacher);
  const googleReady = !loading && auth?.google === true;
  const showLoginLink = !loading && !googleReady;

  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <article className="login-card panel-card about-page" aria-labelledby="about-title">
          <div className="brand login-brand">
            <Lupine className="side-lupine" />
            <div>
              <div className="wordmark">manna<span className="sr-only"> DLS</span></div>
              <div className="brand-sub">AI 賦能英文教師專業學習</div>
            </div>
          </div>
          <h1 id="about-title">關於蔓娜</h1>
          <p className="about-greeting">{ABOUT_GREETING}</p>
          <ul className="about-list">
            {ABOUT_POINTS.map((point) => (
              <li key={point}>{point}</li>
            ))}
          </ul>
          <p>本平台由國科會研究計畫支持。</p>
          <p>
            聯絡：<a href={`mailto:${CONTACT_EMAIL}`}>{CONTACT_EMAIL}</a>（{CONTACT_PERSON}；Anna, Dance with Stars）
          </p>
          <footer className="about-footer">
            {signedIn ? (
              <Link className="primary-button link-button" to="/">
                回到 Manna
              </Link>
            ) : (
              <>
                {googleReady && <GoogleButton label="用 Google 帳號登入" />}
                {showLoginLink && (
                  <Link className="primary-button link-button" to="/login">
                    前往登入頁
                  </Link>
                )}
              </>
            )}
            <p className="about-privacy">
              <Link to="/privacy">隱私說明</Link>：我們存了什麼、不存什麼。
            </p>
          </footer>
        </article>
      </div>
    </>
  );
}
