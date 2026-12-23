import { useId, useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import type { DraftDecision, DraftEvidence, DraftFixAt, DraftReview } from "../../api/types";
import { RATING_LABEL } from "../../lib/prep";
import { ErrorText } from "../common";
import { RevisionHelp } from "./RevisionHelp";

export const DECISIONS = {
  revise: "我會修改",
  keep: "保留原設計",
  not_applicable: "不適用",
} satisfies Record<DraftDecision["choice"], string>;

const MOTHER_TONGUE_GAP = "學習單在需要提供母語支持的地方，仍缺少中文說明或提示。";

// These gap labels are not things that can be "missing", so the common sentence does not fit them.
// Keyed by the label the server stores; checks saved earlier keep the old one.
export const GAP_SENTENCE: Record<string, string> = {
  "各版本都有高層次問題": "學習單有些版本仍缺少分析、評鑑或創造這類高層次問題。",
  "流程對應內容目標": "學習單的教學流程仍缺少對應內容目標的環節。",
  "流程對應語言目標": "學習單的教學流程仍缺少對應語言目標的環節。",
  "評量對應內容目標": "學習單結尾的評量仍缺少對應內容目標的題目或任務。",
  "評量對應語言目標": "學習單結尾的評量仍缺少對應語言目標的題目或任務。",
  "中文說明或提示": MOTHER_TONGUE_GAP,
  "需要處的母語說明或提示": MOTHER_TONGUE_GAP,
};

function gapSentence(gap: string): string {
  return GAP_SENTENCE[gap] ?? `書面依據仍缺少「${gap}」。`;
}

/** The letter a draft block is called: A, B, … Z, then A2, B2, … */
export function blockLetter(index: number): string {
  const letter = String.fromCharCode(65 + index % 26);
  return index < 26 ? letter : `${letter}${Math.floor(index / 26) + 1}`;
}

/** The index of the draft block called `letter` (A is 0, B is 1, … A2 is 26); -1 when it is not a letter. */
export function letterIndex(letter: string): number {
  const match = /^([A-Z])(\d*)$/.exec(letter);
  if (!match) return -1;
  const round = match[2] ? Number(match[2]) - 1 : 0;
  return round < 0 ? -1 : round * 26 + (match[1]!.charCodeAt(0) - 65);
}

/**
 * What a place on the draft (a block's letter) is on the worksheet the check sits beside: `note`
 * follows the draft's name when the worksheet calls the block otherwise (「學習單 D 區」) or no
 * longer has it, and `linked` says whether there is a block to go to.
 */
export interface PlaceOnSheet {
  note: string | null;
  linked: boolean;
}

/** 「區塊 C」, with what the worksheet calls it when that differs: 「區塊 C（學習單 D 區）」. */
function blockName(letter: string, note: string | null): string {
  return note ? `區塊 ${letter}（${note}）` : `區塊 ${letter}`;
}

/** Where the check suggests the change, apart from the evidence it saw. A position only. */
export function fixLabel(fix: DraftFixAt, note: string | null = null): string {
  const block = blockName(fix.block, note);
  return fix.place === "in"
    ? `建議改在${block}`
    : `建議在${block}${note ? "" : " "}${fix.place === "before" ? "前" : "後"}新增一塊`;
}

/** 我會修改／保留原設計／不適用 for one item, with the one-sentence reason 保留原設計 asks for. */
export function ItemDecisions({ item, previous, label, onSave }: {
  item: string;
  previous?: DraftDecision;
  label: string;
  onSave: (decision: DraftDecision) => Promise<void>;
}) {
  const id = useId();
  const [keepOpen, setKeepOpen] = useState(false);
  const [reason, setReason] = useState(previous?.reason ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function save(choice: DraftDecision["choice"]) {
    setBusy(true);
    setError("");
    try {
      await onSave({ item_id: item, choice, reason: choice === "keep" ? reason.trim() : "" });
      setKeepOpen(false);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="draft-review-decisions" role="group" aria-label={`處理 ${label}`}>
      <div className="button-row">
        {(Object.keys(DECISIONS) as DraftDecision["choice"][]).map((choice) => (
          <button key={choice} type="button" className="chip is-small" aria-pressed={previous?.choice === choice}
            disabled={busy} onClick={() => {
              if (choice === "keep") {
                setReason(previous?.reason ?? "");
                setKeepOpen(true);
              } else {
                void save(choice);
              }
            }}>{DECISIONS[choice]}</button>
        ))}
      </div>
      {previous && <p className="meta" role="status">已記錄：{DECISIONS[previous.choice]}{previous.reason && `（${previous.reason}）`}</p>}
      {keepOpen && (
        <form className="draft-review-field" onSubmit={(event) => { event.preventDefault(); void save("keep"); }}>
          <label htmlFor={id} className="field-label">保留理由（一句話）</label>
          <input id={id} value={reason} maxLength={240} disabled={busy}
            onChange={(event) => setReason(event.target.value)} />
          <div className="button-row">
            <button className="primary-button" disabled={busy || !reason.trim()}>儲存理由</button>
            <button type="button" className="text-link is-plain" disabled={busy} onClick={() => setKeepOpen(false)}>取消</button>
          </div>
        </form>
      )}
      <ErrorText message={error} />
    </div>
  );
}

export type DoneDraftCheck = NonNullable<DraftReview["check"]>;

/** 「建議改在區塊 X」: a link to that place when there is somewhere to go. */
function FixPlace({ fix, at, disabled, onFix }: {
  fix: DraftFixAt;
  at: PlaceOnSheet;
  disabled: boolean;
  onFix?: (fix: DraftFixAt) => void;
}) {
  const label = fixLabel(fix, at.note);
  return (
    <p>
      {onFix && at.linked ? (
        <button type="button" className="text-link is-plain" disabled={disabled} onClick={() => onFix(fix)}>{label}</button>
      ) : <span className="meta">{label}</span>}
    </p>
  );
}

/**
 * Every SIOP item with its rating, the gap, the evidence quoted from the draft and where the
 * check suggests the change, and 我會修改／保留原設計／不適用. Shared by the review page (beside
 * the draft's blocks) and the worksheet pages (beside the worksheet): what differs is what a
 * place on the draft points at, so the page passes that in.
 */
export function CheckResults({
  detail,
  check,
  canDecide,
  disabled = false,
  spot = null,
  headRef,
  onDecide,
  onEvidence,
  onFix,
  onManna,
  onManualEdit,
  place,
}: {
  detail: DraftReview;
  check: DoneDraftCheck;
  /** 我會修改／保留原設計／不適用 can be recorded (only on the newest finished check). */
  canDecide: boolean;
  /** The draft is being edited: places and evidence cannot be followed meanwhile. */
  disabled?: boolean;
  /** The item last brought into view. */
  spot?: string | null;
  headRef?: (itemId: string, node: HTMLElement | null) => void;
  onDecide: (decision: DraftDecision) => Promise<void>;
  /** Makes a line of evidence a link to its place; without it the place is only named. */
  onEvidence?: (evidence: DraftEvidence) => void;
  /** Makes 「建議改在區塊 X」 a link. */
  onFix?: (fix: DraftFixAt) => void;
  onManna?: (itemId: string, trigger: HTMLElement | null) => void;
  onManualEdit?: (itemId: string) => void;
  /** Beside a worksheet: what each place (a draft block's letter) is there; the review page has none. */
  place?: (letter: string) => PlaceOnSheet;
}): ReactNode {
  const where = (letter: string): PlaceOnSheet => place?.(letter) ?? { note: null, linked: true };
  const [onlyOpen, setOnlyOpen] = useState(false);
  const [workingOn, setWorkingOn] = useState<{ checkId: number; itemId: string } | null>(null);

  async function decide(decision: DraftDecision) {
    if (onManna && decision.choice === "revise") setWorkingOn({ checkId: check.id, itemId: decision.item_id });
    await onDecide(decision);
    if (onManna && decision.choice !== "revise") {
      setWorkingOn((current) => current?.itemId === decision.item_id ? null : current);
    }
  }
  const decided = new Set(detail.decisions.map((decision) => decision.item_id));
  /** Rated partial or not seen, and nothing recorded for it on this check. */
  const isOpen = (itemId: string) => {
    const judgment = check.items.find((result) => result.id === itemId);
    return judgment !== undefined && judgment.rating !== "met" && !decided.has(itemId);
  };
  const open = detail.items.filter((item) => isOpen(item.id)).length;
  return (
    <>
      <p className="draft-review-open-count" role="status">
        {open > 0
          ? `還有 ${open} 項部分符合或未見的項目還沒處理`
          : "部分符合或未見的項目都處理過了，改完可以按「重新檢核」。"}
      </p>
      <label className="draft-review-only-open">
        <input type="checkbox" checked={onlyOpen} onChange={(event) => { setOnlyOpen(event.target.checked); setWorkingOn(null); }} />{" "}
        只看還沒處理的
      </label>
    <ul className="draft-review-results" key={check.id}>
      {detail.items.filter((item) => !onlyOpen || isOpen(item.id) || (workingOn?.checkId === check.id && workingOn.itemId === item.id)).map((item) => {
        const judgment = check.items.find((result) => result.id === item.id);
        const previous = detail.decisions.find((decision) => decision.item_id === item.id);
        return (
          <li key={item.id} className={spot === item.id ? "is-spot" : undefined}>
            <div className="head-row">
              <h3 tabIndex={-1} ref={headRef ? (node) => headRef(item.id, node) : undefined}>{item.id}　{item.name}</h3>
              <span className={`siop-rating ${judgment ? `is-${judgment.rating}` : "is-none"}`}>
                {judgment ? RATING_LABEL[judgment.rating] : "AI 不評"}
              </span>
            </div>
            {item.scope === "classroom" ? <p className="field-hint">{item.note}</p> : judgment && (
              <>
                <p className="field-hint">{item.question}</p>
                {item.scope === "partial" && <p className="meta">{item.note}</p>}
                {judgment.evidence.length ? (
                  <ul className="draft-review-evidence">
                    {judgment.evidence.map((evidence, index) => {
                      const at = where(evidence.block);
                      const line = `${blockName(evidence.block, at.note)} · 第 ${evidence.line} 行${evidence.page != null ? `（原檔第 ${evidence.page} 頁）` : ""}`;
                      return (
                        <li key={`${index}:${evidence.block}:${evidence.line}`}>
                          {evidence.gone ? (
                            <span className="meta">原本的區塊已經移除</span>
                          ) : (
                            <>
                              {onEvidence && at.linked ? (
                                <button type="button" className="text-link is-plain" disabled={disabled}
                                  onClick={() => onEvidence(evidence)}>{line}</button>
                              ) : <span className="meta">{line}</span>}
                              {evidence.changed && <span className="meta">這一行已經改過</span>}
                            </>
                          )}
                          <blockquote>{evidence.quote}</blockquote>
                        </li>
                      );
                    })}
                  </ul>
                ) : <p>初稿全文未見這項的書面依據。</p>}
                {judgment.gap && <p>{gapSentence(judgment.gap)}</p>}
                {judgment.fix_at && (
                  <FixPlace fix={judgment.fix_at} at={where(judgment.fix_at.block)} disabled={disabled} onFix={onFix} />
                )}
                {judgment.rating !== "met" && canDecide ? (
                  <ItemDecisions item={item.id} previous={previous} label={item.name} onSave={decide} />
                ) : previous && <p className="meta">已記錄：{DECISIONS[previous.choice]}{previous.reason && `（${previous.reason}）`}</p>}
                {canDecide && judgment.rating !== "met" && previous?.choice === "revise" && onManna && (
                  <RevisionHelp key={`${detail.version_no}:${check.id}`} reviewId={detail.id} version={detail.version_no}
                    checkId={check.id} itemId={item.id} onManna={(trigger) => onManna(item.id, trigger)}
                    onManualEdit={onManualEdit ? () => onManualEdit(item.id) : undefined} />
                )}
              </>
            )}
          </li>
        );
      })}
    </ul>
    </>
  );
}
