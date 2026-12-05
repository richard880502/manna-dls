import { useEffect, useState, type FormEvent } from "react";
import { Link, Navigate, useNavigate, useSearchParams } from "react-router";
import { api, errorMessage } from "../api/client";
import type { AuthConfig } from "../api/types";
import { DemoBanner, ErrorText, Loading } from "../components/common";
import { GoogleButton } from "../components/GoogleButton";
import { useApp } from "../context/AppContext";
import { googleErrorMessage, isOwnPage, safeNext } from "../lib/googleLogin";
import { useDocumentTitle } from "../lib/useDocumentTitle";

/** The invite-code form: the only way in before Google sign-in is configured, kept until every
 *  existing account has moved to Google (issue #267). */
function InviteCodeForm({ next }: { next: string }) {
  const { login } = useApp();
  const navigate = useNavigate();
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    const trimmed = code.trim();
    if (!trimmed) {
      setError("請輸入邀請碼。");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await login(trimmed);
      if (isOwnPage(next)) window.location.assign(next);
      else navigate(next, { replace: true });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={onSubmit} noValidate>
      <label className="field-label" htmlFor="invite-code">
        邀請碼
      </label>
      <input
        id="invite-code"
        name="code"
        autoComplete="one-time-code"
        autoCapitalize="off"
        spellCheck={false}
        value={code}
        onChange={(e) => setCode(e.target.value)}
        disabled={busy}
      />
      <ErrorText message={error} />
      <button className="primary-button wide login-submit" type="submit" disabled={busy}>
        {busy ? "登入中…" : "登入"}
      </button>
    </form>
  );
}

export function LoginPage() {
  useDocumentTitle("教師登入");
  const { teacher, token, sessionNotice } = useApp();
  const [params] = useSearchParams();
  const next = safeNext(params.get("next"));
  const googleError = googleErrorMessage(params.get("error"));
  /** undefined while asking; null when the server has no such endpoint (invite codes only). */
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
          {auth !== undefined && (
            <p>
              {google
                ? auth.registration_open
                  ? "用你的 Google 帳戶登入，第一次使用會建立新帳號。"
                  : "用你的 Google 帳戶登入。目前不開放註冊，只有已經有帳號的老師可以登入。"
                : "請輸入研究團隊提供的邀請碼。"}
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
              <details className="login-invite">
                <summary>用邀請碼登入</summary>
                <InviteCodeForm next={next} />
              </details>
            </>
          )}
          {auth === null && <InviteCodeForm next={next} />}
          {auth && !google && <InviteCodeForm next={next} />}
        </section>
      </div>
    </>
  );
}
