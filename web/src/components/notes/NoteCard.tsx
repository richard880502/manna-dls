import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { NOTE_MAX } from "../../lib/blockRevise";
import { InlineConfirm } from "../InlineConfirm";

export function NoteCard({
  className,
  label,
  heading,
  beforeBody,
  note,
  rows,
  busy,
  shared,
  beforeEditActions,
  afterEditActions,
  question,
  focused = false,
  focusOnEdit = false,
  onSave,
  onShare,
  onDelete,
  focusAfterDelete,
}: {
  className: string;
  label: string;
  heading: ReactNode;
  beforeBody?: ReactNode;
  note: string;
  rows: number;
  busy: boolean;
  shared: boolean;
  beforeEditActions?: ReactNode;
  afterEditActions?: ReactNode;
  question: string;
  focused?: boolean;
  focusOnEdit?: boolean;
  onSave: (note: string) => void | Promise<void>;
  onShare: (value: boolean) => void;
  onDelete: () => Promise<void>;
  focusAfterDelete: (card: HTMLElement | null) => HTMLElement | null;
}) {
  const field = useId();
  const card = useRef<HTMLDivElement>(null);
  const editField = useRef<HTMLTextAreaElement>(null);
  const fallback = useRef<HTMLElement | null>(null);
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(note);

  useEffect(() => {
    if (focused) card.current?.scrollIntoView?.({ block: "nearest" });
  }, [focused]);
  useEffect(() => {
    if (editing && focusOnEdit) editField.current?.focus();
  }, [editing, focusOnEdit]);

  return (
    <div ref={card} className={className} role="group" aria-label={label}>
      <p className="anno-head"><b>我的註記</b>{heading}</p>
      {beforeBody}
      {editing ? (
        <form
          className="anno-form"
          onSubmit={(event) => {
            event.preventDefault();
            if (busy) return;
            const saved = onSave(text.trim());
            if (saved) void saved.then(() => setEditing(false));
            else setEditing(false);
          }}
        >
          <label className="sr-only" htmlFor={field}>註記內容</label>
          <textarea
            id={field}
            ref={editField}
            rows={rows}
            maxLength={NOTE_MAX}
            value={text}
            onChange={(event) => setText(event.target.value)}
          />
          <div className="anno-actions">
            <button type="submit" className="primary-button small-button" disabled={busy}>儲存註記</button>
            <button type="button" className="text-link is-plain" onClick={() => setEditing(false)}>取消</button>
          </div>
        </form>
      ) : (
        <>
          <p className="anno-text">{note || "（只標記，沒有寫說明）"}</p>
          <div className="anno-actions">
            <label className="anno-share">
              <input type="checkbox" checked={shared} disabled={busy} onChange={(event) => onShare(event.target.checked)} />
              提供給 AI
            </label>
            {beforeEditActions}
            <button
              type="button"
              className="text-link is-plain"
              onClick={() => {
                setText(note);
                setEditing(true);
              }}
            >
              修改
            </button>
            {afterEditActions}
            <InlineConfirm
              variant="ghost"
              triggerClassName="text-link is-plain"
              groupLabel="確認刪除註記"
              question={question}
              disabled={busy}
              onConfirm={() => {
                fallback.current = focusAfterDelete(card.current);
                return onDelete();
              }}
              focusAfterConfirm={() => fallback.current}
            />
          </div>
        </>
      )}
    </div>
  );
}
