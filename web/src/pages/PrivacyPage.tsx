import { Link } from "react-router";
import { DemoBanner } from "../components/common";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

/**
 * How to ask about or delete one's data. The wording is the PI's to give (issue #267); until then
 * it names the project team.
 */
export const PRIVACY_CONTACT =
  "想查詢、更正或刪除你的資料（包括整個帳號），請聯絡國科會蔓娜計畫團隊。我們確認是你本人之後就會處理。";

/** `/privacy`: no sign-in needed; Google's OAuth consent screen links here too. */
export function PrivacyPage() {
  useDocumentTitle("隱私說明");
  const { token } = useApp();
  return (
    <>
      <DemoBanner />
      <div className="login-shell">
        <article className="login-card panel-card privacy-page" aria-labelledby="privacy-title">
          <h1 id="privacy-title">隱私說明</h1>
          <p>Manna DLS 是國科會蔓娜計畫的研究型備課平台。你用 Google 帳戶登入時，我們這樣處理你的資料：</p>

          <h2>我們存了什麼</h2>
          <ul>
            <li>
              <strong>Google 帳戶的 Email</strong>：加密存放，只有計畫主持人看得到，用來在你換了 Google
              帳戶或需要協助時找到你的帳號。
            </li>
            <li>
              <strong>Google 帳戶編號的雜湊值</strong>：用來認出是你登入，無法從它反推出你的帳戶。
            </li>
            <li>
              <strong>研究編號、學校類型，和你自己填的稱呼與姓氏</strong>。稱呼只有你自己看得到；姓氏只在你分享學習單或資源時選了「王老師」，其他老師才看得到。
            </li>
            <li>
              <strong>名片上的資訊</strong>：一句話介紹、任教學段、科目、關鍵字和年資區間，都要你在「我的名片」勾選「放上名片」才會出現在「王老師」名片上，預設都不公開；年資只顯示區間，不顯示開始任教的學年度。
            </li>
            <li>
              <strong>你在平台上的備課內容和操作紀錄</strong>。研究資料只用研究編號，不含 Email。
            </li>
          </ul>

          <h2>我們不存什麼</h2>
          <ul>
            <li>你的全名和頭像（Google 提供的也不存）。</li>
            <li>你的 Google 密碼：登入在 Google 的頁面完成，我們拿不到。</li>
            <li>我們向 Google 只要求 Email 和帳戶編號，不會讀你的信件、雲端硬碟或通訊錄。</li>
          </ul>

          <h2>聯絡與刪除</h2>
          <p>{PRIVACY_CONTACT}</p>

          <p>
            <Link to={token ? "/" : "/login"}>{token ? "回到 Manna" : "回到登入頁"}</Link>
          </p>
        </article>
      </div>
    </>
  );
}
