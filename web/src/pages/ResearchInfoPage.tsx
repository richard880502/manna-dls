import { Link } from "react-router";
import { api } from "../api/client";
import { DemoBanner, LoadError, Loading } from "../components/common";
import { useApp } from "../context/AppContext";
import { useLoad } from "../lib/useLoad";
import { date } from "../lib/time";
import { useDocumentTitle } from "../lib/useDocumentTitle";

/** `/research-info`: no sign-in needed. */
export function ResearchInfoPage() {
  useDocumentTitle("研究說明");
  const { token } = useApp();
  const { data, error, loading, reload } = useLoad(() => api.researchStatement());
  const statement = data?.statement ?? null;
  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <article className="login-card panel-card privacy-page" aria-labelledby="research-info-title">
          <h1 id="research-info-title">研究說明</h1>
          {loading && <Loading label="正在載入研究說明…" />}
          {!loading && error && <LoadError message={error} retry={reload} />}
          {!loading && !error && !statement && <p>目前還沒有研究說明。</p>}
          {!loading && !error && statement && (
            <>
              <p className="field-hint">
                第 {statement.version_no} 版，{date(statement.published_at)} 發布
              </p>
              <div className="consent-statement is-page">{statement.body}</div>
            </>
          )}

          <p>
            <Link to={token ? "/" : "/login"}>{token ? "回到 Manna" : "回到登入頁"}</Link>
            {" · "}
            <Link to="/terms">服務條款</Link>
            {" · "}
            <Link to="/privacy">隱私說明</Link>
            {" · "}
            <Link to="/about">關於蔓娜</Link>
          </p>
        </article>
      </div>
    </>
  );
}
