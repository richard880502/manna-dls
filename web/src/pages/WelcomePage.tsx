import { useState, type ReactElement } from "react";
import { Link, useNavigate } from "react-router";
import { Loading } from "../components/common";
import { KeywordsEditor } from "../components/settings/KeywordsEditor";
import { ProfileForm } from "../components/settings/ProfileForm";
import { useMyCard } from "../components/settings/myCard";
import { useApp } from "../context/AppContext";
import { useDocumentTitle } from "../lib/useDocumentTitle";

type StepId = "about" | "keywords" | "card";

export function WelcomePage(): ReactElement {
  const { config, communityEnabled } = useApp();
  const navigate = useNavigate();
  useDocumentTitle("歡迎");
  const [step, setStep] = useState(0);
  // The steps are 個人設定's fields split in three, so they share her card.
  const { card, error: cardError, reload: reloadCard, setCard, keywords } = useMyCard(communityEnabled);

  // The card step only exists while the community is on, so the step list is built during render.
  const steps: { id: StepId; title: string }[] = [
    { id: "about", title: "關於你" },
    { id: "keywords", title: "我的關鍵字" },
  ];
  if (communityEnabled) steps.push({ id: "card", title: "社群名片" });

  // Clamp so a step list that shrinks (community turned off mid-flow) cannot index past the end.
  const index = Math.min(step, steps.length - 1);
  const current = steps[index] ?? { id: "about", title: "關於你" };
  const isLast = index === steps.length - 1;

  const finish = () => navigate("/", { replace: true });
  const next = () => {
    if (isLast) finish();
    else setStep(index + 1);
  };

  if (config === null) return <Loading />;

  return (
    <section className="welcome-page" aria-labelledby="welcome-title">
      <div className="welcome-head">
        <h1 id="welcome-title">歡迎來到 Manna</h1>
        <Link to="/" replace className="text-link welcome-later">
          稍後再說
        </Link>
      </div>
      <p className="field-hint">這些都可以之後在「個人設定」再設定。</p>
      <p className="welcome-step">
        第 {index + 1} 步，共 {steps.length} 步：{current.title}
      </p>

      {current.id === "about" && (
        <div className="welcome-step-body">
          <h2>關於你</h2>
          <p className="field-hint">讓 Manna 知道怎麼稱呼你；開始任教學年度幫 Manna 調整建議。都是選填，之後可以再改。</p>
          <ProfileForm
            parts={["names", "avatar", "years"]}
            card={card}
            cardError={cardError}
            onCard={setCard}
            source="onboarding"
            saveLabel="儲存，下一步"
            onSaved={next}
            actions={
              <button type="button" className="text-link is-plain" onClick={next}>
                略過
              </button>
            }
          />
        </div>
      )}

      {current.id === "keywords" && (
        <div className="welcome-step-body">
          <h2>我的關鍵字</h2>
          <p className="field-hint">
            寫下你教的年級、科目或在意的事，最多 4 個，只有你看得到
            {communityEnabled ? "；選「其他老師」的才會出現在你的名片上。" : "。"}
          </p>
          {/* Keywords save as they are added (and switched), so both buttons here only move on. */}
          <KeywordsEditor
            onChange={reloadCard}
            card={keywords}
          />
          <div className="welcome-actions">
            <button type="button" className="primary-button" onClick={next}>
              {isLast ? "完成" : "下一步"}
            </button>
            <button type="button" className="text-link is-plain" onClick={next}>
              略過
            </button>
          </div>
        </div>
      )}

      {current.id === "card" && (
        <div className="welcome-step-body">
          <h2>社群名片</h2>
          <p className="field-hint">
            其他老師在社群點你的名字，會看到你的名片和用公開名稱分享的作品。名片上還可以放下面這些資訊，每一項右邊選「其他老師」才會顯示，預設都是「只有我」。
          </p>
          <ProfileForm
            parts={["card"]}
            card={card}
            cardError={cardError}
            onCard={setCard}
            source="onboarding"
            saveLabel="儲存，完成"
            onSaved={finish}
            actions={
              <button type="button" className="text-link is-plain" onClick={finish}>
                略過
              </button>
            }
          />
        </div>
      )}
    </section>
  );
}
