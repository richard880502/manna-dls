import { useLayoutEffect, type RefObject } from "react";

/**
 * A textarea that grows with what is typed. Its CSS sets the floor and the ceiling (min-height
 * and max-height in lines); past the ceiling it scrolls. `refitKey` is anything that changes how
 * tall the same text is (the worksheet pane's scale): the field is measured again when it changes.
 */
export function useAutoGrow(
  ref: RefObject<HTMLTextAreaElement | null>,
  value: string,
  { refitOnWidthChange = false, refitKey }: { refitOnWidthChange?: boolean; refitKey?: unknown } = {},
) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const fit = () => {
      el.style.height = "auto";
      if (el.scrollHeight > 0) el.style.height = `${el.scrollHeight}px`;
    };
    fit();
    if (!refitOnWidthChange || typeof ResizeObserver !== "function") return;
    let width = el.clientWidth;
    const observer = new ResizeObserver(() => {
      if (el.clientWidth === width) return;
      width = el.clientWidth;
      fit();
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref, value, refitOnWidthChange, refitKey]);
}
