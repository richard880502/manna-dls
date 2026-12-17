import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { api } from "../../api/client";
import type { PrepTurn } from "../../api/types";

/** 滿意度調查 (#616)：一個做出來的結果（學習單、評量、分層練習、課堂活動、教學套件）後面的一列 1–5 分。 */
const SCORES = [1, 2, 3, 4, 5];
const SCORE_LABELS = ["1 分，很不滿意", "2 分，不太滿意", "3 分，普通", "4 分，滿意", "5 分，很滿意"];
/** 原因代碼與文字；順序就是存回去的順序（去重也照這個順序）。 */
const REASONS = [
  { code: "difficulty", label: "太難或太簡單" },
  { code: "wrong_content", label: "內容有錯" },
  { code: "off_text", label: "和課文無關" },
  { code: "not_as_asked", label: "沒照我的要求" },
  { code: "format", label: "格式不好" },
  { code: "too_slow", label: "等太久" },
];
const FAILED = "沒有存到，請再按一次。";

/**
 * 滿意度調查 (#616)：按一個分數就立刻存（連同目前選到的原因與留言），原因與留言也是按一下就存。
 * 「這次不評」只記一次略過，之後按「我要評分」可以再評。
 */
export function RatingBar({ sessionId, turn }: { sessionId: number; turn: PrepTurn }) {
  const ids = useId();
  const [score, setScore] = useState<number | null>(turn.rating?.score ?? null);
  const [reasons, setReasons] = useState<string[]>(turn.rating?.reasons ?? []);
  const [comment, setComment] = useState<string>(turn.rating?.comment ?? "");
  const [skipped, setSkipped] = useState<boolean>(turn.rating?.skipped ?? false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<boolean>(false);
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const asked = useRef(false);

  // 問題第一次出現時記一次（老師有沒有看到它）；失敗就算了，不擋老師。
  useEffect(() => {
    if (asked.current || turn.rating) return;
    asked.current = true;
    void api.showRating(sessionId, turn.id).catch(() => undefined);
  }, [sessionId, turn.id, turn.rating]);

  async function send(next: { score: number; reasons: string[]; comment: string | null }) {
    setSaved(false);
    setError(null);
    try {
      await api.saveRating(sessionId, turn.id, next);
      setSaved(true);
    } catch {
      // 存失敗：老師選的都留著，再按一次就好。
      setError(FAILED);
    }
  }

  function choose(value: number) {
    setScore(value);
    void send({ score: value, reasons, comment: comment.trim() === "" ? null : comment });
  }

  function toggle(code: string) {
    if (score === null) return;
    const next = reasons.includes(code)
      ? reasons.filter((reason) => reason !== code)
      : REASONS.map((reason) => reason.code).filter((reason) => reason === code || reasons.includes(reason));
    setReasons(next);
    void send({ score, reasons: next, comment: comment.trim() === "" ? null : comment });
  }

  function saveComment() {
    if (score === null) return;
    const text = comment.trim();
    setComment(text);
    void send({ score, reasons, comment: text === "" ? null : text });
  }

  async function skip() {
    setError(null);
    try {
      await api.skipRating(sessionId, turn.id);
      setSkipped(true);
    } catch {
      setError(FAILED);
    }
  }

  function move(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
    event.preventDefault();
    const step = event.key === "ArrowRight" ? 1 : SCORES.length - 1;
    buttons.current[(index + step) % SCORES.length]?.focus();
  }

  if (skipped) {
    return (
      <section className="prep-rating" aria-labelledby={`${ids}-skipped`}>
        <p className="prep-rating-skipped" id={`${ids}-skipped`}>
          已略過評分。
          <button type="button" className="prep-tool" onClick={() => setSkipped(false)}>
            我要評分
          </button>
        </p>
      </section>
    );
  }

  return (
    <section className="prep-rating" aria-labelledby={`${ids}-title`}>
      <h3 className="prep-rating-title" id={`${ids}-title`}>
        這次的結果你滿意嗎？
      </h3>
      <div className="prep-rating-scale" role="radiogroup" aria-labelledby={`${ids}-title`}>
        {SCORES.map((value, index) => (
          <button
            key={value}
            ref={(node) => {
              buttons.current[index] = node;
            }}
            type="button"
            role="radio"
            aria-checked={score === value}
            aria-label={SCORE_LABELS[index]}
            tabIndex={score === value || (score === null && index === 0) ? 0 : -1}
            onClick={() => choose(value)}
            onKeyDown={(event) => move(event, index)}
          >
            {value}
          </button>
        ))}
      </div>
      <div className="prep-rating-ends">
        <span>很不滿意</span>
        <span>很滿意</span>
      </div>
      {score !== null && (
        <>
          <p className="prep-rating-why">可以再告訴我們原因（可複選）</p>
          <div className="prep-rating-reasons">
            {REASONS.map(({ code, label }) => (
              <button
                key={code}
                type="button"
                className="prep-rating-reason"
                aria-pressed={reasons.includes(code)}
                onClick={() => toggle(code)}
              >
                {label}
              </button>
            ))}
          </div>
          <label className="prep-rating-comment-label" htmlFor={`${ids}-comment`}>
            留言（選填）
          </label>
          <textarea
            id={`${ids}-comment`}
            className="prep-rating-comment"
            maxLength={500}
            value={comment}
            onChange={(event) => setComment(event.target.value)}
          />
          <button type="button" className="prep-tool" onClick={saveComment}>
            儲存留言
          </button>
        </>
      )}
      <button type="button" className="prep-tool" onClick={() => void skip()}>
        這次不評
      </button>
      {error !== null && (
        <p className="prep-rating-error" role="alert">
          {error}
        </p>
      )}
      {saved && error === null && (
        <p className="prep-rating-saved" role="status">
          已記錄，謝謝！
        </p>
      )}
    </section>
  );
}
