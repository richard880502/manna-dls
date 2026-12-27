import { Link } from "react-router";
import { DemoBanner } from "../components/common";
import { useApp } from "../context/AppContext";
import { CONTACT_EMAIL, CONTACT_PERSON } from "../lib/contact";
import { TERMS, TERMS_VERSION } from "../lib/terms";
import { useDocumentTitle } from "../lib/useDocumentTitle";

/** `/terms`: no sign-in needed. */
export function TermsPage() {
  useDocumentTitle("服務條款");
  const { token } = useApp();
  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <article className="login-card panel-card privacy-page" aria-labelledby="terms-title">
          <h1 id="terms-title">服務條款</h1>
          <p>版本：{TERMS_VERSION}</p>

          {TERMS.map((part) => (
            <section key={part.title}>
              <h2>{part.title}</h2>
              <ul>
                {part.points.map((point) => (
                  <li key={point}>{point}</li>
                ))}
              </ul>
            </section>
          ))}

          <h2>聯絡我們</h2>
          <p>
            有任何問題，請寫信給計畫聯絡窗口{" "}
            <a href={`mailto:${CONTACT_EMAIL}`}>{CONTACT_EMAIL}</a>（{CONTACT_PERSON}）。
          </p>

          <p>
            <Link to={token ? "/" : "/login"}>{token ? "回到 Manna" : "回到登入頁"}</Link>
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
