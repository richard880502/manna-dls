import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from "react";
import { api, errorMessage } from "../../api/client";
import type { WorksheetPolishDecision, WorksheetPolishPreview, WorksheetPolishTarget } from "../../api/types";
import { useAiEnabled } from "../../context/AppContext";
import { Dialog } from "../Dialog";
import { ErrorText, Loading } from "../common";
import type { WorksheetController } from "./useWorksheet";

type OpenPolish = (target: WorksheetPolishTarget, label: string, original: string, trigger: HTMLButtonElement) => void;
const PolishContext = createContext<OpenPolish | null>(null);

export function TextPolishButton({ target, label, value, disabled }: {
  target: WorksheetPolishTarget;
  label: string;
  value: string;
  disabled: boolean;
}) {
  const open = useContext(PolishContext);
  if (!open) return null;
  return (
    <button type="button" lang="zh-Hant" className="text-link is-plain ws-text-polish-action"
      aria-label={`潤飾 ${label}`} disabled={disabled || !/[a-z]/i.test(value)}
      onClick={(event) => open(target, label, value, event.currentTarget)}>
      潤飾
    </button>
  );
}

export function WorksheetPolish({ worksheetId, ws, children }: {
  worksheetId: number;
  ws: Pick<WorksheetController, "flush" | "refresh">;
  children: ReactNode;
}) {
  const aiEnabled = useAiEnabled();
  const [label, setLabel] = useState<string | null>(null);
  const [preview, setPreview] = useState<WorksheetPolishPreview | null>(null);
  const [edited, setEdited] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const trigger = useRef<HTMLButtonElement>(null);
  const returnFocus = useCallback(() => trigger.current, []);

  async function run(operation: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await operation();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function flush() {
    const failed = await ws.flush();
    if (failed) throw new Error(`沒有儲存成功：${failed}`);
  }

  const open: OpenPolish = (target, fieldLabel, original, button) => {
    trigger.current = button;
    setLabel(fieldLabel);
    setPreview(null);
    setEdited(null);
    void run(async () => {
      await flush();
      setPreview(await api.polishWorksheetText(worksheetId, target, original));
    });
  };

  function decide(decision: WorksheetPolishDecision) {
    if (!preview) return;
    void run(async () => {
      if (decision.choice !== "reject") await flush();
      await api.decideWorksheetPolish(worksheetId, preview.id, decision);
      if (decision.choice !== "reject") await ws.refresh();
      setLabel(null);
    });
  }

  return (
    <PolishContext.Provider value={aiEnabled ? open : null}>
      {children}
      {label !== null && (
        <Dialog title={`潤飾 ${label}`} size="large" busy={busy} dirty={edited !== null && edited !== preview?.suggestion}
          returnFocus={returnFocus} onClose={() => setLabel(null)}>
          {!preview && busy && <Loading label="Manna 正在潤飾這個欄位…" />}
          {preview && (
            <>
              <div className="ws-text-polish-comparison">
                <div><h3>原文</h3><p lang="en">{preview.original}</p></div>
                <div>
                  <h3>Manna 的建議</h3>
                  {edited === null ? <p lang="en">{preview.suggestion}</p> : (
                    <textarea lang="en" aria-label="修改後文字" rows={5} disabled={busy} value={edited}
                      onChange={(event) => setEdited(event.target.value)} />
                  )}
                </div>
              </div>
              <div className="button-row">
                {edited === null ? (
                  <>
                    <button type="button" className="primary-button" disabled={busy} onClick={() => decide({ choice: "adopt" })}>採用</button>
                    <button type="button" className="secondary-button" disabled={busy} onClick={() => setEdited(preview.suggestion)}>修改</button>
                  </>
                ) : (
                  <button type="button" className="primary-button" disabled={busy || !edited.trim()}
                    onClick={() => decide({ choice: "revise", text: edited })}>修改後採用</button>
                )}
                <button type="button" className="text-link is-plain" disabled={busy} onClick={() => decide({ choice: "reject" })}>不用</button>
              </div>
            </>
          )}
          <ErrorText message={error} />
        </Dialog>
      )}
    </PolishContext.Provider>
  );
}
