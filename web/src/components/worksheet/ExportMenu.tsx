import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { WsExportPart, WsLevel } from "../../api/types";
import { saveBlob } from "../../lib/download";
import { Dialog, DialogCancel } from "../Dialog";

const ITEMS = [
  { id: "student-docx", label: "學生版 Word" },
  { id: "student-pdf", label: "學生版 PDF" },
  { id: "teacher-docx", label: "教師版 Word" },
  { id: "teacher-pdf", label: "教師版 PDF" },
] as const;

export function ExportMenu({
  worksheetId,
  level,
  levelLabel = null,
  hasPrepSession = false,
  disabled = false,
  beforeExport,
  onError,
  footnote,
  suggestions,
  triggerClassName = "secondary-button small-button",
}: {
  worksheetId: number;
  level: WsLevel;
  levelLabel?: string | null;
  hasPrepSession?: boolean;
  disabled?: boolean;
  beforeExport?: () => Promise<string | null | undefined | void>;
  onError: (message: string | null) => void;
  footnote?: string;
  /** Manna's suggestions still waiting on 一般版: said before 一般版 is exported without them (#689). */
  suggestions?: { waiting: number; disabled: boolean; onTakeAll: () => void };
  /** The trigger's look; a toolbar passes its own (#570). */
  triggerClassName?: string;
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [selected, setSelected] = useState<WsExportPart[]>([]);
  const [withText, setWithText] = useState(false);
  const [activity, setActivity] = useState(false);
  const [activityError, setActivityError] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const choices = useRef<HTMLFieldSetElement>(null);
  const returnFocus = useCallback(() => trigger.current, []);

  useEffect(() => {
    if (!open || !hasPrepSession) return undefined;
    let active = true;
    api.worksheetExportOptions(worksheetId).then(
      (options) => { if (active) setActivity(options.activity); },
      () => { if (active) setActivityError(true); },
    );
    return () => { active = false; };
  }, [open, hasPrepSession, worksheetId]);

  function toggle(part: WsExportPart) {
    setSelected((parts) => parts.includes(part) ? parts.filter((p) => p !== part) : [...parts, part]);
  }

  async function run() {
    if (selected.length === 0 || busy) return;
    setOpen(false);
    setBusy(true);
    onError(null);
    try {
      const failed = await beforeExport?.();
      if (failed) throw new Error(failed);
      const single = ITEMS.find(({ id }) => selected.length === 1 && selected[0] === id);
      const { blob, filename } = single
        ? await api.exportWorksheet(worksheetId, {
            format: single.id.endsWith("-pdf") ? "pdf" : "docx",
            level,
            audience: single.id.startsWith("student-") ? "student" : "teacher",
            ...(withText ? { with_text: true } : {}),
          })
        : await api.exportWorksheetBundle(worksheetId, level, selected, withText);
      saveBlob(blob, filename);
    } catch (err) {
      onError(err instanceof Error && !("status" in err) ? `沒有匯出：${err.message}` : errorMessage(err));
    } finally {
      setBusy(false);
      trigger.current?.focus();
    }
  }

  return (
    <>
      <button
        ref={trigger}
        type="button"
        className={triggerClassName}
        aria-haspopup="dialog"
        disabled={disabled || busy}
        onClick={() => {
          setSelected([]);
          setWithText(false);
          setActivity(false);
          setActivityError(false);
          setOpen(true);
        }}
      >
        {busy ? "匯出中…" : "匯出"}
      </button>
      {open && (
        <Dialog
          title={levelLabel ? `匯出：${levelLabel}` : "匯出學習單"}
          initialFocus="input[type=checkbox]"
          onClose={() => setOpen(false)}
          returnFocus={returnFocus}
        >
          <fieldset className="ws-export-choices" ref={choices}>
            <legend>要匯出的項目</legend>
            {ITEMS.map(({ id, label }) => (
              <label key={id}>
                <input type="checkbox" checked={selected.includes(id)} onChange={() => toggle(id)} />
                {label}
              </label>
            ))}
            {activity && (
              <label>
                <input type="checkbox" checked={selected.includes("activity")} onChange={() => toggle("activity")} />
                課堂活動 Word
              </label>
            )}
          </fieldset>
          <label className="ws-export-text">
            <input type="checkbox" checked={withText} onChange={(e) => setWithText(e.target.checked)} />
            列印時附上課文
          </label>
          <p className="quiet-note">預設不附：課文可能有著作權，只在需要時附上。</p>
          {suggestions && level === "standard" && suggestions.waiting > 0 && (
            <p className="ws-suggest">
              一般版還有 {suggestions.waiting} 個建議沒有加入，匯出的檔案不會有這些內容。
              <button
                type="button"
                className="text-link is-plain"
                disabled={suggestions.disabled}
                onClick={() => {
                  suggestions.onTakeAll();
                  // The note goes with its button.
                  choices.current?.querySelector("input")?.focus();
                }}
              >
                全部加入
              </button>
            </p>
          )}
          {activityError && <p role="status">無法確認是否有可匯出的課堂活動。</p>}
          {footnote && <p className="quiet-note">{footnote}</p>}
          <div className="button-row">
            <DialogCancel />
            <button type="button" className="primary-button" disabled={selected.length === 0} onClick={() => void run()}>
              {selected.length > 1 ? "下載 ZIP" : "下載"}
            </button>
          </div>
        </Dialog>
      )}
    </>
  );
}
