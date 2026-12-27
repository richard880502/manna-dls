import { Link } from "react-router";
import { DemoBanner } from "../components/common";
import { api } from "../api/client";
import { useApp } from "../context/AppContext";
import { CONTACT_EMAIL, CONTACT_PERSON } from "../lib/contact";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { useLoad } from "../lib/useLoad";

/** `/privacy`: no sign-in needed; Google's OAuth consent screen links here too. */
export function PrivacyPage() {
  useDocumentTitle("隱私說明");
  const { token } = useApp();
  // Teachers are asked from the day the first 研究說明 is published.
  const research = useLoad(() => api.researchStatement(), undefined, { optional: true }).data?.statement;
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
              <strong>研究編號、學校類型，和你自己填的稱呼與公開名稱</strong>。稱呼只有你自己看得到；公開名稱只在你用它分享學習單或資源時，其他老師才看得到（研究編號不會給其他老師看）。
            </li>
            <li>
              <strong>名片上的資訊</strong>：一句話介紹、任教學段、科目、關鍵字和年資區間，都要你在「個人設定」把「誰看得到」選成「其他老師」才會出現在名片上，預設都是「只有我」；年資只顯示區間，不顯示開始任教的學年度。
            </li>
            <li>
              <strong>你選或上傳的大頭貼</strong>（選填）：上傳的圖片會由伺服器重新存成正方形的 JPEG，拍攝地點等資訊不會留下。它只出現在你的名片、帳號選單和用公開名稱分享的作品旁；匿名分享的作品不會顯示。請不要放學生的照片。
            </li>
            <li>
              <strong>你在平台上的備課內容和操作紀錄</strong>。研究資料只用研究編號，不含 Email。
            </li>
          </ul>
          <p>
            備課時，你提供的課文與要求會交給 AI 模型處理（國網中心或 OpenAI
            的模型）。我們比較不同模型時，會隨機分配模型給每段備課對話，並請你為結果評分；分數與意見只用於改進平台與研究。
          </p>
          <p>
            你上傳的圖片、掃描檔和部分 PDF 會送到國網中心辨識文字；教材 PDF 的頁面（每份最多 40 頁）也會轉成圖片送去，請 AI 描述頁面上的圖，讓你用圖片的內容也找得到教材；Word 檔裡的圖和你上傳的圖片檔，同樣會送到國網中心請 AI 描述。你上傳或貼上的教材，文字也會送到國網中心建立搜尋索引；你搜尋教材時輸入的字會一起送去比對，所以用意思相近的字詞也找得到。索引存在平台的資料庫，你自己的教材只有你搜尋得到，刪除教材時索引會一起刪除。
          </p>

          {research && (
            <>
              <h2>研究使用</h2>
              <p>
                你的使用紀錄要經過你同意才會用於研究。註冊時或登入後會問你一次，之後可以在「個人設定」更改；不同意也能正常使用平台。研究目的、資料範圍和撤回方式寫在
                <Link to="/research-info">研究說明</Link>。
              </p>
            </>
          )}

          <h2>我們不存什麼</h2>
          <ul>
            <li>你的全名和 Google 帳戶的大頭貼。</li>
            <li>你的 Google 密碼：登入在 Google 的頁面完成，我們拿不到。</li>
            <li>我們向 Google 只要求 Email 和帳戶編號，不會讀你的信件、雲端硬碟或通訊錄。</li>
          </ul>

          <h2>聯絡與刪除</h2>
          <p>
            想查詢、更正或刪除你的資料（包括整個帳號），請寫信給計畫聯絡窗口{" "}
            <a href={`mailto:${CONTACT_EMAIL}`}>{CONTACT_EMAIL}</a>（{CONTACT_PERSON}）。我們確認是你本人之後就會處理。
          </p>
          <p>對這個研究或平台有任何疑問，也歡迎寫信到同一個信箱。</p>

          <p>
            <Link to={token ? "/" : "/login"}>{token ? "回到 Manna" : "回到登入頁"}</Link>
            {" · "}
            <Link to="/terms">服務條款</Link>
            {" · "}
            <Link to="/about">關於蔓娜</Link>
          </p>
        </article>
      </div>
    </>
  );
}
