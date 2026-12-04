import type { CoreQuestion, RevisionBookmark } from "../../api/types";
import type { CellState } from "../../lib/core";
import { linkKey } from "../../lib/coreRevision";
import { shortDate } from "../../lib/time";

interface RevisionCellProps {
  question: CoreQuestion;
  focusId: number;
  cellId: string;
  before: string;
  cell: CellState;
  bookmarks: RevisionBookmark[];
  ticked: Set<string>;
  onAnswer: (value: string) => void;
  onTick: (eventId: number, on: boolean) => void;
}

/** One question while revising: the answer from before teaching, the editable one, the ⚠️ bookmarks. */
export function RevisionCell({
  question,
  focusId,
  cellId,
  before,
  cell,
  bookmarks,
  ticked,
  onAnswer,
  onTick,
}: RevisionCellProps) {
  const tickedCount = bookmarks.filter((b) => ticked.has(linkKey(focusId, question.id, b.event_id))).length;
  return (
    <fieldset className="core-cell revision-cell" aria-labelledby={`${cellId}-label`}>
      <p id={`${cellId}-label`} className="core-question">
        <span className="core-qid">{question.id}</span>
        {question.prompt}
      </p>
      <div className="revision-pair">
        <div className="revision-before">
          <p className="before-after-label">教之前</p>
          <p className="before-after-text">{before.trim() ? before : "（當時沒有寫）"}</p>
        </div>
        <div className="revision-after">
          <label className="before-after-label" htmlFor={`${cellId}-answer`}>
            下次再教
          </label>
          <textarea
            id={`${cellId}-answer`}
            rows={4}
            value={cell.answer}
            placeholder={cell.noIdea ? "教之前標為「目前沒有想法」，現在想到了可以寫在這裡。" : "可以不改，想補充再寫。"}
            onChange={(e) => onAnswer(e.target.value)}
          />
        </div>
      </div>
      {bookmarks.length > 0 && (
        <details className="revision-bookmarks">
          <summary>
            ⚠️ 上課時的標記（{bookmarks.length}）{tickedCount > 0 ? `・已選 ${tickedCount} 則` : ""}
          </summary>
          <ul>
            {bookmarks.map((b) => {
              const id = `${cellId}-bm-${b.event_id}`;
              return (
                <li key={b.event_id}>
                  <label htmlFor={id} className="check-row">
                    <input
                      id={id}
                      type="checkbox"
                      checked={ticked.has(linkKey(focusId, question.id, b.event_id))}
                      onChange={(e) => onTick(b.event_id, e.target.checked)}
                    />
                    <span>
                      <strong>{shortDate(b.run_date)}</strong> {b.note.trim() || "（沒有備註）"}
                      <small className="quiet-note"> 這個想法來自這次上課</small>
                    </span>
                  </label>
                </li>
              );
            })}
          </ul>
        </details>
      )}
    </fieldset>
  );
}
