import { useCallback, useEffect, useRef, useState } from "react";
import { scrollToEl } from "./scroll";

const NONE: ReadonlySet<string> = new Set();
/** How long a worksheet block stays lit after the check pointed at it. */
const LIT_MS = 4000;

export interface BlockSpotFocus {
  /** Focused instead when the block is not on the page. */
  fallback: () => HTMLElement | null;
}

/**
 * Gives focus to a block of the editor (a section, not focusable itself) without scrolling again:
 * `tabindex="-1"` for as long as it holds focus.
 */
function focusBlock(el: HTMLElement) {
  if (!el.hasAttribute("tabindex")) {
    el.setAttribute("tabindex", "-1");
    el.addEventListener("blur", () => el.removeAttribute("tabindex"), { once: true });
  }
  el.focus({ preventScroll: true });
}

/**
 * Brings a worksheet block (the editor's blocks carry `sheet-block-<id>`) into view and lights it
 * for a moment: what 「建議改在區塊 X」 of the draft's SIOP check does. `lit` goes to the workspace's
 * `highlight`. `delayMs` waits for the editor to be on screen (a tab that was hidden, the options).
 * `focus` moves focus to the block after the scroll: for a link that hides itself on the way (the
 * check's tab beside the conversation), so focus does not fall back to the page.
 */
export function useBlockSpot() {
  const [lit, setLit] = useState<ReadonlySet<string>>(NONE);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const scroll = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => {
    clearTimeout(timer.current);
    clearTimeout(scroll.current);
  }, []);
  const show = useCallback((blockId: string, delayMs = 0, focus?: BlockSpotFocus) => {
    clearTimeout(timer.current);
    clearTimeout(scroll.current);
    setLit(new Set([blockId]));
    timer.current = setTimeout(() => setLit(NONE), LIT_MS);
    scroll.current = setTimeout(() => {
      const el = document.getElementById(`sheet-block-${blockId}`);
      scrollToEl(el, "center");
      if (!focus) return;
      if (el) focusBlock(el);
      else focus.fallback()?.focus();
    }, delayMs);
  }, []);
  return { lit, show };
}
