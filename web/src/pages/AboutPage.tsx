import { Link } from "react-router";
import { api } from "../api/client";
import { AboutText } from "../components/about/AboutText";
import { DemoBanner } from "../components/common";
import { GoogleButton } from "../components/GoogleButton";
import { Lupine } from "../components/shell/Lupine";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";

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
          <AboutText />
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
