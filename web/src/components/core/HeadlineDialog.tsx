import { useId, useState, type FormEvent } from "react";
import { ErrorText } from "../common";
import { Dialog, useDialogGuard } from "../Dialog";
import { HEADLINE_MAX } from "../../lib/coreRevision";
import { useAction } from "../../lib/useAction";

function HeadlineForm({
  onDone,
  onClose,
}: {
  onDone: (headline: string | null) => Promise<void>;
  onClose: () => void;
}) {
  const id = useId();
  const [text, setText] = useState("");
  const { busy, error, run } = useAction();
  const requestClose = useDialogGuard({ busy, dirty: text.trim() !== "" });

  function submit(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    const headline = text.trim();
    void run(() => onDone(headline || null), { keepBusyOnSuccess: true });
  }

  return (
    <form className="headline-form" onSubmit={submit} aria-label="這次你多想到了什麼？">
      <p className="quiet-note">用一句話就好，首頁會把它放在標題；不想寫可以略過。</p>
      <label className="field-label" htmlFor={id}>
        這次你多想到了什麼？
      </label>
      <input id={id} value={text} maxLength={HEADLINE_MAX} disabled={busy} onChange={(e) => setText(e.target.value)} />
      <p className="quiet-note">{text.length} / {HEADLINE_MAX}</p>
      <ErrorText message={error} />
      <div className="button-row">
        <button type="submit" className="primary-button" disabled={busy || !text.trim()}>
          {busy ? "儲存中…" : "儲存這一句"}
        </button>
        <button type="button" className="text-link is-plain" disabled={busy} onClick={() => void run(() => onDone(null), { keepBusyOnSuccess: true })}>
          略過
        </button>
        <button type="button" className="text-link is-plain" disabled={busy} onClick={requestClose ?? onClose}>
          回去再看看
        </button>
      </div>
    </form>
  );
}

/** Asked once the teacher finishes revising; `onDone(null)` is 略過. */
export function HeadlineDialog({
  onDone,
  onClose,
}: {
  onDone: (headline: string | null) => Promise<void>;
  onClose: () => void;
}) {
  return (
    <Dialog title="這次你多想到了什麼？" onClose={onClose}>
      <HeadlineForm onDone={onDone} onClose={onClose} />
    </Dialog>
  );
}
