import { useCallback, useRef, type RefObject } from "react";

/**
 * A dialog opened from a start card (the guided start and the review start, #396): `openDialog`
 * remembers the control that opened it, and `returnFocus` gives the focus back to it when the dialog
 * closes without a choice, or to the card's heading when that control is gone.
 */
export function useDialogOpener<D>(setDialog: (d: D) => void, headingRef: RefObject<HTMLElement | null>) {
  /** What had the focus when a dialog opened: it gets it back when the dialog closes without a choice. */
  const openerRef = useRef<HTMLElement | null>(null);

  /** A dialog opens: what had the focus is remembered, so closing it without choosing gives it back. */
  function openDialog(next: D, opener: Element | null = document.activeElement) {
    // Safari and Firefox on macOS leave the focus on the body after a click: only a real control is
    // remembered, so anything else falls back to the card's heading.
    const control = opener instanceof HTMLElement && opener !== document.body && !opener.matches(":disabled");
    openerRef.current = control ? opener : null;
    setDialog(next);
  }

  const returnFocus = useCallback(() => {
    const opener = openerRef.current;
    if (opener?.isConnected) return opener;
    return headingRef.current;
  }, [headingRef]);

  return { openDialog, returnFocus };
}
