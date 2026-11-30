import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { NOTE_MAX } from "../../lib/blockRevise";

export interface NoteDraftValue {
  note: string;
  shared: boolean;
}

export function NoteDraftForm({
  heading,
  rows,
  placeholder,
  busy,
  revising = false,
  initialShare = true,
  onSave,
  onSaveAndRevise,
  onCancel,
}: {
  heading: ReactNode;
  rows: number;
  placeholder: string;
  busy: boolean;
  revising?: boolean;
  initialShare?: boolean;
  onSave: (value: NoteDraftValue) => void;
  onSaveAndRevise?: (value: NoteDraftValue) => void;
  onCancel: () => void;
}) {
  const id = useId();
  const input = useRef<HTMLTextAreaElement>(null);
  const [note, setNote] = useState("");
  const [shared, setShared] = useState(initialShare);
  useEffect(() => {
    input.current?.focus();
  }, []);

  const draft = { note: note.trim(), shared };

  return (
    <form
      className="anno-note is-draft"
      aria-label="新增註記"
      lang="zh-Hant"
      onSubmit={(event) => {
        event.preventDefault();
        if (!busy) onSave(draft);
      }}
    >
      <p className="anno-head"><b>新增註記</b>{heading}</p>
      <label className="sr-only" htmlFor={id}>註記內容</label>
      <textarea
        id={id}
        ref={input}
        rows={rows}
        maxLength={NOTE_MAX}
        value={note}
        placeholder={placeholder}
        onChange={(event) => setNote(event.target.value)}
      />
      <div className="anno-actions">
        <label className="anno-share">
          <input type="checkbox" checked={shared} onChange={(event) => setShared(event.target.checked)} />
          提供給 AI
        </label>
        <button
          type="submit"
          className={onSaveAndRevise ? "secondary-button small-button" : "primary-button small-button"}
          disabled={busy}
        >
          儲存註記
        </button>
        {onSaveAndRevise && (
          <button
            type="button"
            className="primary-button small-button"
            disabled={busy || revising || !shared || !draft.note}
            onClick={() => onSaveAndRevise(draft)}
          >
            儲存並請 Manna 改
          </button>
        )}
        <button type="button" className="text-link is-plain" onClick={onCancel}>取消</button>
      </div>
    </form>
  );
}
