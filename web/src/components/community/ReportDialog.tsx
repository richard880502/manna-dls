import { useId, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { CommunityReportReason } from "../../api/types";
import { useDialogGuard } from "../Dialog";
import { ErrorText } from "../common";

/** The three fixed reasons, in the words a teacher would use (the PI's list uses the same). */
export const REPORT_REASONS: ReadonlyArray<{ value: CommunityReportReason; label: string; hint: string }> = [
  { value: "broken_link", label: "連結打不開", hint: "連結壞了、已經不見，或點開不是說明的內容" },
  { value: "inappropriate", label: "內容不適合", hint: "不適合給老師或學生看，或放了學生的個資" },
  { value: "copyright", label: "可能侵犯著作權", hint: "看起來是別人的圖片、講義或文章" },
];
export const REPORT_REASON_LABEL: Record<CommunityReportReason, string> = {
  broken_link: "連結打不開",
  inappropriate: "內容不適合",
  copyright: "可能侵犯著作權",
};
export const MAX_REPORT_NOTE = 300;

/**
 * What can be reported. A 學習單 or 資源 is a number and has the three fixed reasons; a 名片 is an
 * opaque key and its only reportable part is the personal info, so it has no reasons at all.
 */
export type ReportTarget =
  | { kind: "worksheet" | "resource"; id: number }
  | { kind: "teacher"; id: string };

/**
 * 「回報」 on a post of someone else, or on a card: a text button that opens the form right below it.
 * The form is not a dialog of its own because the button sits inside the detail dialog or the preview,
 * and a dialog does not nest (a press in the second counts as outside the first and closes it).
 * Nothing is hidden by a report; the PI looks at it, and the form says who reads it.
 */
export function ReportButton(target: ReportTarget) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="text-link is-plain" aria-expanded={open} onClick={() => setOpen(!open)}>
        回報
      </button>
      {open && <ReportForm target={target} onDone={() => setOpen(false)} />}
    </>
  );
}

function ReportForm({ target, onDone }: { target: ReportTarget; onDone: () => void }) {
  const noteId = useId();
  const [reason, setReason] = useState<CommunityReportReason | null>(null);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [sent, setSent] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const isCard = target.kind === "teacher";
  // A card report has no reason to pick, so only the note counts as "dirty" there.
  const dirty = !sent && (isCard ? note.trim() !== "" : reason !== null || note.trim() !== "");
  useDialogGuard({ busy, dirty });

  async function submit() {
    const text = note.trim();
    if (isCard) {
      const key = target.id;
      await send(() => api.community.reportTeacher(key, text ? { note: text } : {}));
      return;
    }
    if (reason === null) {
      setError("請先選一個原因。");
      return;
    }
    const id = target.id;
    const body = { reason, ...(text ? { note: text } : {}) };
    await send(() =>
      target.kind === "worksheet"
        ? api.community.reportWorksheet(id, body)
        : api.community.reportResource(id, body),
    );
  }

  /** The busy flag and the error text live here so a post report and a card report behave the same. */
  async function send(call: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await call();
      setSent(true);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const label = isCard ? "回報這張名片" : "回報這則分享";

  if (sent) {
    return (
      <section className="com-report" aria-label={label}>
        <p role="status">已經送給主持人，謝謝你。主持人會看過再決定怎麼處理。</p>
        <button type="button" className="text-link is-plain" onClick={onDone}>
          收起
        </button>
      </section>
    );
  }
  return (
    <section className="com-report" aria-label={label}>
      <h3>{isCard ? "這張名片的介紹有什麼問題？" : "這則分享有什麼問題？"}</h3>
      {!isCard && (
        <fieldset className="com-share-field">
          <legend>原因</legend>
          {REPORT_REASONS.map((r) => (
            <label key={r.value} className="check-row">
              <input type="radio" name="report-reason" checked={reason === r.value} onChange={() => setReason(r.value)} />
              <span>
                {r.label}
                <span className="field-hint">（{r.hint}）</span>
              </span>
            </label>
          ))}
        </fieldset>
      )}
      <div>
        <label className="field-label" htmlFor={noteId}>
          {isCard ? "哪裡不適合？（可以不填）" : "補充說明（可以不填）"}
        </label>
        <textarea
          id={noteId}
          rows={3}
          maxLength={MAX_REPORT_NOTE}
          value={note}
          onChange={(e) => setNote(e.target.value)}
        />
        <p className="field-hint">
          {note.length} / {MAX_REPORT_NOTE} 字。請不要寫學生的姓名或其他個資。
        </p>
      </div>
      <p className="com-privacy">
        {isCard
          ? "名片主人不會知道是誰回報的，其他老師也看不到；主持人（研究團隊）看得到你的代號和補充說明。回報不會自動隱藏，由主持人決定。"
          : "作者不會知道是誰回報的，其他老師也看不到；主持人（研究團隊）看得到你的代號和補充說明。回報不會自動下架，由主持人決定。"}
      </p>
      <ErrorText message={error} />
      <div className="button-row">
        <button type="button" className="primary-button" disabled={busy} onClick={() => void submit()}>
          {busy ? "送出中…" : "送出回報"}
        </button>
        <button type="button" className="text-link is-plain" disabled={busy} onClick={onDone}>
          取消
        </button>
      </div>
    </section>
  );
}
