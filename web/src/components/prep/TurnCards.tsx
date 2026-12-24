import type {
  PrepAskResult,
  PrepResources,
  PrepReviseResult,
  PrepTurn,
} from "../../api/types";
import {
  changedBlocksLine,
  KIND_LABEL,
} from "../../lib/prep";
import { PictureOutcomeList } from "./ImageAttach";
import { SectionTools } from "./SectionTools";
import { FollowUps } from "./ChatCard";
import { materialTitle } from "../../lib/materials";

/** 找教學資源: curriculum rows, the teacher's own materials, and the note. */
export function ResourcesCard({
  resources,
  onOpenMaterial,
}: {
  resources: PrepResources;
  onOpenMaterial: (id: number) => void;
}) {
  return (
    <div className="prep-resources">
      {resources.curriculum.length > 0 && (
        <section className="prep-section" aria-label="課綱條目">
          <h3 className="prep-result-title">課綱條目</h3>
          <ul className="prep-curriculum">
            {resources.curriculum.map((c) => (
              <li key={c.code}>
                <code className="prep-code">{c.code}</code>
                <span>{c.text}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {resources.materials.length > 0 && (
        <section className="prep-section" aria-label="你的教材">
          <h3 className="prep-result-title">你的教材</h3>
          <ul className="prep-material-links">
            {resources.materials.map((m) => (
              <li key={m.id}>
                <button type="button" className="text-link" onClick={() => onOpenMaterial(m.id)}>
                  {materialTitle(m)}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {resources.note && <p className="quiet-note">{resources.note}</p>}
    </div>
  );
}

/** 直接問 AI: the answer, with the follow-up questions as chips. */
export function AskCard({
  result,
  interactionId,
  disabled,
  onFollowUp,
}: {
  result: PrepAskResult;
  interactionId: number | null;
  disabled: boolean;
  onFollowUp: (question: string) => void;
}) {
  return (
    <div className="prep-answer">
      <p className="prep-pre">{result.answer}</p>
      <SectionTools name="這個回答" text={result.answer} interactionId={interactionId} />
      <FollowUps questions={result.follow_ups} disabled={disabled} onFollowUp={onFollowUp} />
    </div>
  );
}

/** A revision by typed instruction: Manna's reply and which blocks changed in which version. */
export function ReviseCard({
  result,
  labels,
  interactionId,
}: {
  result: PrepReviseResult;
  labels: Record<string, string> | undefined;
  interactionId: number | null;
}) {
  return (
    <div className="prep-answer">
      <p className="prep-pre">{result.reply}</p>
      <PictureOutcomeList outcomes={result.pictures} />
      {result.changed_block_ids.length > 0 && (
        <p className="prep-changed" role="status">
          已修改：{changedBlocksLine(result.changed_block_ids, labels)}
          {result.version_no !== null ? `（第 ${result.version_no} 版）` : ""}
        </p>
      )}
      <SectionTools name="這次修改" text={result.reply} interactionId={interactionId} />
    </div>
  );
}

/**
 * A worksheet turn as the conversation shows it: its title, version and state, and a way to put it
 * in the pane beside the conversation (the preview itself is not repeated here).
 */
export function WorksheetTurnCard({
  turn,
  current,
  split,
  narrow,
  onShow,
}: {
  turn: PrepTurn;
  current: boolean;
  split: boolean;
  narrow: boolean;
  onShow: () => void;
}) {
  const ref = turn.worksheet;
  const running = turn.status === "running" || (ref?.running ?? false);
  const title = ref?.title.trim() || KIND_LABEL[turn.kind];
  return (
    <div className="prep-sheet-summary">
      <p className="prep-sheet-summary-line">
        <strong>{title}</strong>
        {ref && ref.version_no >= 1 && <span className="soft-tag">第 {ref.version_no} 版</span>}
        <span className="quiet-note">{running ? "Manna 正在做…" : turn.status === "failed" ? "沒有完成" : "做好了"}</span>
      </p>
      {ref &&
        (current && !narrow ? (
          <p className="quiet-note">{running ? "做好後會顯示在左邊" : "已顯示在左邊"}</p>
        ) : (
          <button type="button" className="text-link" onClick={onShow}>
            {narrow ? "去看學習單" : "在左邊看"}
          </button>
        ))}
      {!ref && running && split && narrow && (
        <button type="button" className="text-link" onClick={onShow}>
          去看學習單
        </button>
      )}
    </div>
  );
}
