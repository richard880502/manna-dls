import type { ReactNode } from "react";
import { useAction } from "../lib/useAction";
import { useLoad } from "../lib/useLoad";
import { Dialog } from "./Dialog";
import { ErrorText, Loading } from "./common";

interface DeletePreview<P> {
  key: number;
  load: () => Promise<P>;
  describe: (preview: P) => ReactNode;
}

/** When a preview is requested, wait for it before allowing deletion. A failed read uses the general warning. */
export function ConfirmDeleteDialog<P>({
  title,
  confirmLabel = "永久刪除",
  preview,
  note,
  showFinalWarning = true,
  className = "material-delete",
  remove,
  returnFocus,
  onClose,
}: {
  title: string;
  confirmLabel?: string;
  preview?: DeletePreview<P>;
  /** A static warning, also used when the requested preview is unavailable. */
  note: ReactNode;
  showFinalWarning?: boolean;
  className?: string;
  remove: () => Promise<void>;
  returnFocus: () => HTMLElement | null;
  onClose: () => void;
}) {
  const { data, loading } = useLoad(() => preview?.load() ?? Promise.resolve(null), preview?.key, {
    enabled: preview !== undefined,
    optional: true,
  });
  const { busy, error, run } = useAction();

  return (
    <Dialog
      title={title}
      role="alertdialog"
      initialFocus="[data-delete-cancel]"
      returnFocus={returnFocus}
      onClose={onClose}
      busy={busy}
    >
      <div className={className}>
        {loading ? <Loading /> : preview && data !== null ? preview.describe(data) : <p>{note}</p>}
        {showFinalWarning && <p>刪除後無法復原。</p>}
        <div className="button-row">
          <button
            type="button"
            className="danger-button"
            disabled={loading || busy}
            onClick={() => void run(remove, { keepBusyOnSuccess: true })}
          >
            {busy ? "刪除中…" : confirmLabel}
          </button>
          <button type="button" className="text-link is-plain" data-delete-cancel disabled={busy} onClick={onClose}>
            取消
          </button>
        </div>
        <ErrorText message={error} />
      </div>
    </Dialog>
  );
}
