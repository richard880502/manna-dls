import { useState, type MouseEvent, type ReactNode } from "react";
import { useConfirmFocus } from "../lib/useConfirmFocus";

export function InlineConfirm({
  triggerLabel = "刪除",
  triggerAria,
  question,
  confirmLabel = "確定刪除",
  cancelLabel,
  groupLabel = "確認刪除",
  variant = "link",
  triggerClassName,
  triggerDisabled = false,
  className,
  as: Group = "span",
  disabled = false,
  disableCancel = false,
  open,
  onOpenChange,
  onConfirm,
  onCancel,
  returnFocus,
  focusAfterConfirm,
  closeOnConfirm = false,
}: {
  /** Pass null when a separate menu controls the prompt. */
  triggerLabel?: string | null;
  triggerAria?: string;
  question: ReactNode;
  confirmLabel?: string;
  cancelLabel?: string;
  groupLabel?: string;
  variant?: "link" | "ghost";
  triggerClassName?: string;
  /** The trigger itself cannot be pressed (`disabled` is for the confirm button). */
  triggerDisabled?: boolean;
  className?: string;
  as?: "div" | "span";
  disabled?: boolean;
  disableCancel?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  onConfirm: (event: MouseEvent<HTMLButtonElement>) => void | Promise<void>;
  onCancel?: () => void;
  returnFocus?: () => HTMLElement | null;
  /** Focus a stable element when confirmation removes this control. */
  focusAfterConfirm?: () => HTMLElement | null;
  closeOnConfirm?: boolean;
}) {
  const [localOpen, setLocalOpen] = useState(false);
  const asking = open ?? localOpen;
  const { triggerRef, safeRef } = useConfirmFocus(asking, returnFocus);
  const ghost = variant === "ghost";
  const plain = ghost ? "ghost-button small-button" : "text-link is-plain";

  function changeOpen(next: boolean) {
    if (open === undefined) setLocalOpen(next);
    onOpenChange?.(next);
  }

  async function confirm(event: MouseEvent<HTMLButtonElement>) {
    if (closeOnConfirm) changeOpen(false);
    await onConfirm(event);
    if (!focusAfterConfirm) return;
    // An async deletion can remove the entire row. Restore focus after React commits the removal.
    window.setTimeout(() => {
      if (document.activeElement !== document.body) return;
      const target = focusAfterConfirm();
      if (target?.isConnected) target.focus();
    }, 0);
  }

  if (!asking) {
    return triggerLabel === null ? null : (
      <button
        type="button"
        ref={triggerRef}
        className={triggerClassName ?? plain}
        aria-label={triggerAria}
        disabled={triggerDisabled}
        onClick={() => changeOpen(true)}
      >
        {triggerLabel}
      </button>
    );
  }

  return (
    <Group className={className ?? (ghost ? "confirm-row" : undefined)} role="group" aria-label={groupLabel}>
      {question}
      <button
        type="button"
        className={ghost ? plain : "text-link is-danger"}
        disabled={disabled}
        onClick={(event) => void confirm(event)}
      >
        {confirmLabel}
      </button>
      <button
        type="button"
        ref={safeRef}
        className={plain}
        disabled={disableCancel}
        onClick={() => {
          changeOpen(false);
          onCancel?.();
        }}
      >
        {cancelLabel ?? (ghost ? "取消" : "不刪")}
      </button>
    </Group>
  );
}
