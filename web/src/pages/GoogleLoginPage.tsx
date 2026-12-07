import { useEffect, useRef, useState, type FormEvent } from "react";
import { Link, useNavigate, useSearchParams } from "react-router";
import { ApiError, api, errorMessage } from "../api/client";
import type { SchoolTrack } from "../api/types";
import { DemoBanner, ErrorText, Loading } from "../components/common";
import { useApp } from "../context/AppContext";
import { isOwnPage, safeNext } from "../lib/googleLogin";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { PUBLIC_NAME_MAX } from "../components/community/ShareNameField";

const TRACKS: ReadonlyArray<readonly [SchoolTrack, string]> = [
  ["general", "普高（普通型高中）"],
  ["vocational", "技高（技術型高中）"],
  ["comprehensive", "綜高（綜合型高中）"],
];

type Stage = { kind: "finishing" } | { kind: "register" } | { kind: "failed"; message: string };

/**
 * `/login/google?next=`: where the API sends the browser after Google. It trades the one-time
 * ticket (an HttpOnly cookie) for a session; a new Google account fills in 完成註冊 first.
 */
export function GoogleLoginPage() {
  const { signIn } = useApp();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const next = safeNext(params.get("next"));
  const [stage, setStage] = useState<Stage>({ kind: "finishing" });
  useDocumentTitle(stage.kind === "register" ? "完成註冊" : "Google 登入");
  // The ticket works once: never ask twice, even when React runs the effect twice.
  const asked = useRef(false);

  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    api.googleFinish()
      .then((result) => {
        if ("token" in result) {
          signIn(result);
          if (isOwnPage(next)) window.location.assign(next);
          else navigate(next, { replace: true });
        } else {
          setStage({ kind: "register" });
        }
      })
      .catch((err: unknown) => setStage({ kind: "failed", message: errorMessage(err) }));
  }, [next, navigate, signIn]);

  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <section className="login-card panel-card" aria-labelledby="google-login-title">
          {stage.kind === "finishing" && (
            <>
              <h1 id="google-login-title">Google 登入</h1>
              <Loading label="正在完成登入…" />
            </>
          )}
          {stage.kind === "failed" && (
            <>
              <h1 id="google-login-title">Google 登入</h1>
              <ErrorText message={stage.message} />
              <p>
                <Link to={next === "/" ? "/login" : `/login?next=${encodeURIComponent(next)}`}>回到登入頁</Link>
              </p>
            </>
          )}
          {stage.kind === "register" && <RegisterForm />}
        </section>
      </div>
    </>
  );
}

function RegisterForm() {
  const { signIn } = useApp();
  const navigate = useNavigate();
  const [track, setTrack] = useState<SchoolTrack | null>(null);
  const [name, setName] = useState("");
  const [publicNameValue, setPublicNameValue] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expired, setExpired] = useState(false);

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (!track) {
      setError("請選擇學校類型。");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const displayName = name.trim();
      const publicName = publicNameValue.trim();
      const session = await api.googleRegister({
        school_track: track,
        ...(displayName ? { display_name: displayName } : {}),
        ...(publicName ? { public_name: publicName } : {}),
      });
      signIn(session);
      // A new account goes through the welcome steps (#313 B); each can be skipped.
      navigate("/welcome", { replace: true });
    } catch (err) {
      setError(errorMessage(err));
      // 401: the ticket ran out (30 minutes) or was used; 403/409: nothing to retry here.
      setExpired(err instanceof ApiError && [401, 403, 409].includes(err.status));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form onSubmit={onSubmit} noValidate aria-labelledby="google-login-title">
      <h1 id="google-login-title">完成註冊</h1>
      <p>這是你第一次用這個 Google 帳戶登入 Manna。選好學校類型就可以開始備課。</p>
      <fieldset className="register-tracks" disabled={busy}>
        <legend className="field-label">學校類型（必選）</legend>
        {TRACKS.map(([value, label]) => (
          <label key={value} className="check-row">
            <input
              type="radio"
              name="school_track"
              value={value}
              checked={track === value}
              onChange={() => setTrack(value)}
            />
            {label}
          </label>
        ))}
        <p className="field-hint">之後要改學校類型，請聯絡計畫團隊。</p>
      </fieldset>
      <label className="field-label" htmlFor="register-name">
        稱呼（選填）
      </label>
      <input
        id="register-name"
        maxLength={20}
        placeholder="例如：林老師"
        value={name}
        disabled={busy}
        onChange={(e) => setName(e.target.value)}
      />
      <p className="field-hint">只有你自己看得到，首頁會這樣稱呼你。之後可以在帳號選單改。</p>
      <label className="field-label" htmlFor="register-public-name">
        公開名稱（選填）
      </label>
      <input
        id="register-public-name"
        maxLength={PUBLIC_NAME_MAX}
        placeholder="例如：小林老師"
        value={publicNameValue}
        disabled={busy}
        onChange={(e) => setPublicNameValue(e.target.value)}
      />
      <p className="field-hint">分享學習單時其他老師看到的名字；不填也可以匿名分享。之後可以在「個人設定」改。</p>
      <div className="notice notice-info register-privacy">
        我們只存你的 Email（加密，只有計畫主持人看得到），研究資料只用研究編號。不存全名、Google 的大頭貼和
        Google 密碼；公開名稱是選填的，只在你用它分享時才會顯示。
        <a href="/privacy" target="_blank" rel="noopener">
          完整的隱私說明
        </a>
      </div>
      <ErrorText message={error} />
      {expired ? (
        <p>
          <Link to="/login">回到登入頁，重新用 Google 登入</Link>
        </p>
      ) : (
        <button className="primary-button wide login-submit" type="submit" disabled={busy}>
          {busy ? "建立帳號中…" : "完成註冊"}
        </button>
      )}
    </form>
  );
}
