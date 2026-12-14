import { useLoad } from "../lib/useLoad";
import { Link, Navigate, useSearchParams } from "react-router";
import { api } from "../api/client";
import { DemoBanner, ErrorText, LoadError, Loading } from "../components/common";
import { Lupine } from "../components/shell/Lupine";
import { GoogleButton } from "../components/GoogleButton";
import { useApp } from "../context/AppContext";
import { googleErrorMessage, isOwnPage, safeNext } from "../lib/googleLogin";
import { useDocumentTitle } from "../lib/useDocumentTitle";

export function LoginPage() {
  useDocumentTitle("教師登入");
  const { teacher, token, sessionNotice } = useApp();
  const [params] = useSearchParams();
  const next = safeNext(params.get("next"));
  const googleError = googleErrorMessage(params.get("error"));
  const { data: auth, loading, error, reload } = useLoad(api.authConfig);

  if (token && teacher) return <Navigate to={isOwnPage(next) ? "/" : next} replace />;
  const google = auth?.google === true;

  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <section className="login-card panel-card" aria-labelledby="login-title">
          <div className="brand login-brand">
            <Lupine className="side-lupine" />
            <div>
              <div className="wordmark">manna<span className="sr-only"> DLS</span></div>
              <div className="brand-sub">AI 賦能英文教師專業學習</div>
            </div>
          </div>
          <h1 id="login-title">教師登入</h1>
          <p className="login-about">第一次來？先看看<Link to="/about">蔓娜是什麼</Link>。</p>
          {loading && <Loading />}
          {google && (
            <p>
              {auth.registration_open
                ? "用你的 Google 帳戶登入，第一次使用會建立新帳號。"
                : "用你的 Google 帳戶登入。目前不開放註冊，只有已經有帳號的老師可以登入。"}
              平台只以研究編號識別你，不會顯示真實姓名。
            </p>
          )}
          {sessionNotice && <div className="notice notice-warn">{sessionNotice}</div>}
          <ErrorText message={googleError} />
          {google && (
            <>
              <div className="login-google">
                <GoogleButton next={next} />
              </div>
              <p className="login-privacy">
                <Link to="/privacy">隱私說明</Link>：我們存了什麼、不存什麼。
              </p>
            </>
          )}
          {error && <LoadError message="暫時無法連線，請稍後再試。" retry={reload} />}
          {auth && !google && (
            <div className="notice notice-warn" role="alert">
              目前無法登入：這個站還沒有設定 Google 登入。請聯絡計畫團隊。
            </div>
          )}
        </section>
      </div>
    </>
  );
}
