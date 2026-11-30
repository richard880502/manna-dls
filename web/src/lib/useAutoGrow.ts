import { useLayoutEffect, type RefObject } from "react";

/**
 * A textarea that grows with what is typed. Its CSS sets the floor and the ceiling (min-height
 * and max-height in lines); past the ceiling it scrolls.
 */
export function useAutoGrow(
  ref: RefObject<HTMLTextAreaElement | null>,
  value: string,
  { refitOnWidthChange = false }: { refitOnWidthChange?: boolean } = {},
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
  }, [ref, value, refitOnWidthChange]);
}
