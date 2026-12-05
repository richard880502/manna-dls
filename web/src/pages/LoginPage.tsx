import { useEffect, useState } from "react";
import { Link, Navigate, useSearchParams } from "react-router";
import { api } from "../api/client";
import type { AuthConfig } from "../api/types";
import { DemoBanner, ErrorText, Loading } from "../components/common";
import { GoogleButton } from "../components/GoogleButton";
import { useApp } from "../context/AppContext";
import { googleErrorMessage, safeNext } from "../lib/googleLogin";
import { useDocumentTitle } from "../lib/useDocumentTitle";

export function LoginPage() {
  useDocumentTitle("教師登入");
  const { teacher, token, sessionNotice } = useApp();
  const [params] = useSearchParams();
  const next = safeNext(params.get("next"));
  const googleError = googleErrorMessage(params.get("error"));
  /** undefined while asking; null when the server could not be asked. */
  const [auth, setAuth] = useState<AuthConfig | null | undefined>(undefined);

  useEffect(() => {
    let current = true;
    api.authConfig()
      .then((value) => { if (current) setAuth(value); })
      .catch(() => { if (current) setAuth(null); });
    return () => { current = false; };
  }, []);

  if (token && teacher) return <Navigate to="/" replace />;
  const google = auth?.google === true;

  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <section className="login-card panel-card" aria-labelledby="login-title">
          <div className="brand login-brand">
            <div className="brand-mark star-mascot" aria-hidden="true">
              <span className="star" />
            </div>
            <div>
              <div className="brand-name">Manna DLS</div>
              <div className="brand-sub">AI 賦能英文教師專業學習</div>
            </div>
          </div>
          <h1 id="login-title">教師登入</h1>
          {auth === undefined && <Loading />}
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
          {auth !== undefined && !google && (
            <div className="notice notice-warn" role="alert">
              {auth === null
                ? "連不上伺服器，請稍後重新整理再試。"
                : "目前無法登入：這個站還沒有設定 Google 登入。請聯絡計畫團隊。"}
            </div>
          )}
        </section>
      </div>
    </>
  );
}
