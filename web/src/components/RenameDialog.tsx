import { useId, useState, type FormEvent } from "react";
import { useAction } from "../lib/useAction";
import { ErrorText } from "./common";
import { Dialog, useDialogGuard } from "./Dialog";

interface RenameFields {
  label: string;
  initial: string;
  emptyMessage: string;
  maxLength?: number;
  saveLabel?: string;
  saveButtonClassName?: string;
  formClassName?: string;
  onSave: (title: string) => Promise<void>;
}

function RenameForm({
  title: heading,
  label,
  initial,
  emptyMessage,
  maxLength,
  saveLabel = "儲存",
  saveButtonClassName = "primary-button",
  formClassName = "rename-form",
  onSave,
  onClose,
}: RenameFields & { title: string; onClose: () => void }) {
  const id = useId();
  const [title, setTitle] = useState(initial);
  const { busy, error, setError, run } = useAction();
  const trimmed = title.trim();
  const dirty = trimmed !== initial.trim();
  const requestClose = useDialogGuard({ busy, dirty });

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (busy) return;
    if (!trimmed) {
      setError(emptyMessage);
      return;
    }
    if (!dirty) {
      onClose();
      return;
    }
    void run(() => onSave(trimmed), { keepBusyOnSuccess: true });
  }

  return (
    <form className={formClassName} onSubmit={onSubmit} aria-label={heading}>
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <input id={id} value={title} onChange={(event) => setTitle(event.target.value)} maxLength={maxLength} disabled={busy} />
      <ErrorText message={error} />
      <div className="button-row">
        <button className={saveButtonClassName} type="submit" disabled={busy}>
          {busy ? "儲存中…" : saveLabel}
        </button>
        <button type="button" className="text-link is-plain" disabled={busy} onClick={requestClose ?? onClose}>
          取消
        </button>
      </div>
    </form>
  );
}

/** Rename a material, unit or lesson. The dialog stays open and keeps the name on save failure. */
export function RenameDialog({
  title,
  returnFocus,
  onClose,
  ...fields
}: RenameFields & {
  title: string;
  returnFocus: () => HTMLElement | null;
  onClose: () => void;
}) {
  return (
    <Dialog title={title} returnFocus={returnFocus} onClose={onClose}>
      <RenameForm {...fields} title={title} onClose={onClose} />
    </Dialog>
  );
}
