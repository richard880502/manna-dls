import { createContext, useCallback, useEffect, useState } from "react";

// 學習單的紙張隨 pane 的寬度放大：對話收合、pane 變寬時，紙張和它的字級一起長上去（#349）。
// 不用 CSS zoom、不用 container query：sheet 裡的 .ws-note-pop 是 position: fixed，containment 或 zoom 會放錯位置。

/** The paper's width at scale 1, rem (tokens.css --sheet-w). */
export const SHEET_REM = 47.5;
/** The pane's side padding, both sides together, rem (prep.css: var(--space-lg) each). */
export const PANE_PAD_REM = 3;
export const SCALE_STEP = 0.125;
export const SCALE_MAX = 1.5;

/**
 * The scale the worksheet pane draws its paper at (1 outside a pane). The paper's fields set their
 * height in px, so they read it to measure themselves again when it changes.
 */
export const SheetScaleContext = createContext(1);

export function remPx(): number {
  try {
    return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  } catch {
    return 16;
  }
}

/** How much larger the paper is drawn in a pane `paneRem` wide: 1 until a larger step fits, in steps of 0.125, at most 1.5. */
export function sheetScaleFor(paneRem: number): number {
  if (!Number.isFinite(paneRem) || paneRem <= 0) return 1;
  const fit = (paneRem - PANE_PAD_REM) / SHEET_REM;
  const stepped = Math.floor(fit / SCALE_STEP + 1e-9) * SCALE_STEP;
  return Math.min(SCALE_MAX, Math.max(1, stepped));
}

/** Watches the pane and returns the scale for its width now; 1 while `enabled` is false or nothing can be measured. */
export function useSheetScale(enabled: boolean): [ref: (el: HTMLElement | null) => void, scale: number] {
  const [pane, setPane] = useState<HTMLElement | null>(null);
  const [scale, setScale] = useState(1);

  useEffect(() => {
    const el = pane;
    if (!enabled || !el || typeof ResizeObserver !== "function") return undefined;
    const observer = new ResizeObserver(() => {
      const next = sheetScaleFor(el.getBoundingClientRect().width / remPx());
      setScale((prev) => (prev === next ? prev : next));
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [pane, enabled]);

  // Measured here and not in an effect: a setState from a ref callback is flushed before the browser
  // paints, so the paper is never drawn at scale 1 and then jumps (#349). The observer keeps it right
  // when the pane changes size later.
  const ref = useCallback((el: HTMLElement | null) => {
    setPane(el);
    if (el) setScale(sheetScaleFor(el.getBoundingClientRect().width / remPx()));
  }, []);
  return [ref, enabled ? scale : 1];
}
