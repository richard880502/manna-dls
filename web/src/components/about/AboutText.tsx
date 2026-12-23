import type { ReactNode } from "react";
import { CONTACT_EMAIL, CONTACT_PERSON } from "../../lib/contact";

// In three parts so the wide pop-up can break the greeting between its sentences only; joined with nothing.
const ABOUT_GREETING_PARTS = [
  "In Lak'ech Ala K'in! 歡迎你來到蔓娜（Manna）世界。",
  "「Manna」 源自聖經，代表無窮資源陪你走一段教學的路；",
  "「蔓娜」象徵我們如藤蔓般連結、延伸與共生。",
];

const ABOUT_POINTS = [
  "在這裡，你可以依據 SIOP 歷程備課，並產生（差異化）學習單。",
  "在這裡，你可以記錄自己的課堂，記下「有好事」或「有問題」的瞬間。",
  "在這裡，你可以反思你的教學，想想自己哪裡很棒、哪裡可以再進步。",
  "在這裡，你可以分享、收藏、交流，見證我們怎麼成為一片星空。",
];

/**
 * The introduction the project leader wrote, shared by `/about` and the pop-up. With `greetingId`
 * the greeting can take focus, so the pop-up opens at the top of the text. `mark` is drawn beside
 * the greeting.
 */
export function AboutText({ greetingId, mark }: { greetingId?: string; mark?: ReactNode }) {
  const greeting = (
    <p className="about-greeting" id={greetingId} tabIndex={greetingId ? -1 : undefined}>
      {ABOUT_GREETING_PARTS.map((part) => (
        <span key={part}>{part}</span>
      ))}
    </p>
  );
  return (
    <>
      {mark ? (
        <div className="about-head">
          {mark}
          {greeting}
        </div>
      ) : (
        greeting
      )}
      <ul className="about-list">
        {ABOUT_POINTS.map((point) => (
          <li key={point}>{point}</li>
        ))}
      </ul>
      <p>本平台由國科會研究計畫支持。</p>
      <p>
        聯絡：<a href={`mailto:${CONTACT_EMAIL}`}>{CONTACT_EMAIL}</a>（{CONTACT_PERSON}；Anna, Dance with Stars）
      </p>
    </>
  );
}
