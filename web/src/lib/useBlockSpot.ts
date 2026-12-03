import { useCallback, useEffect, useRef, useState } from "react";
import { scrollToEl } from "./scroll";

const NONE: ReadonlySet<string> = new Set();
/** How long a worksheet block stays lit after the check pointed at it. */
const LIT_MS = 4000;

/**
 * Brings a worksheet block (the editor's blocks carry `sheet-block-<id>`) into view and lights it
 * for a moment: what 「建議改在區塊 X」 of the draft's SIOP check does. `lit` goes to the workspace's
 * `highlight`. `delayMs` waits for the editor to be on screen (a tab that was hidden, the options).
 */
export function useBlockSpot() {
  const [lit, setLit] = useState<ReadonlySet<string>>(NONE);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const scroll = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => {
    clearTimeout(timer.current);
    clearTimeout(scroll.current);
  }, []);
  const show = useCallback((blockId: string, delayMs = 0) => {
    clearTimeout(timer.current);
    clearTimeout(scroll.current);
    setLit(new Set([blockId]));
    timer.current = setTimeout(() => setLit(NONE), LIT_MS);
    scroll.current = setTimeout(
      () => scrollToEl(document.getElementById(`sheet-block-${blockId}`), "center"),
      delayMs,
    );
  }, []);
  return { lit, show };
}
