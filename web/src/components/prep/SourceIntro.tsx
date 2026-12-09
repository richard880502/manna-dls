import { DRAFT_CHECK_QUESTION } from "../../lib/prep";

/**
 * A conversation opened for a worksheet (用對話修改), before its first turn: what it can do. A
 * worksheet converted from 初稿檢核 also says that Manna reads the draft's check, with a question to
 * start from (put in the bar, not sent: the teacher picks the item first). A worksheet not made
 * yet is made from its settings form beside it first (#345).
 */
export function SourceIntro({
  draftReview,
  made = true,
  disabled,
  onAsk,
}: {
  draftReview: boolean;
  /** The worksheet has content (false: its settings form is beside the conversation). */
  made?: boolean;
  disabled: boolean;
  onAsk: (text: string) => void;
}) {
  if (!made) {
    return (
      <div className="prep-source-intro">
        <p>這份學習單還沒產生。在左邊選好設定，按「產生學習單」；產生之後就能請 Manna 修改。</p>
      </div>
    );
  }
  return (
    <div className="prep-source-intro">
      <p>
        說說想怎麼改這份學習單，或在學習單上按「改這一區」只改一區。Manna 改好會存成新的版本，不滿意可以整輪復原。
      </p>
      {draftReview && (
        <>
          <p>Manna 讀得到這份初稿最近一次的 SIOP 檢核（哪些項目部分符合或未見、缺什麼、在哪一區），可以照檢核結果問怎麼改。學習單上方的「SIOP 檢核」分頁，隨時可以打開檢核結果對照著改。</p>
          <div className="prep-chips" role="group" aria-label="可以這樣問">
            <button type="button" className="prep-chip" disabled={disabled} onClick={() => onAsk(DRAFT_CHECK_QUESTION)}>
              {DRAFT_CHECK_QUESTION}
            </button>
          </div>
        </>
      )}
    </div>
  );
}
