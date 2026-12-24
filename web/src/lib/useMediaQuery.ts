import { useCallback, useSyncExternalStore } from "react";

/**
 * From this width the sidebar is a column beside the page (or a rail) instead of a drawer, and the
 * greeting sits in the top bar instead of on the page. Same width in styles/shell.css and tokens.css.
 */
export const WIDE_QUERY = "(min-width: 56.25rem)";

function match(query: string): MediaQueryList | null {
  try {
    return typeof window.matchMedia === "function" ? window.matchMedia(query) : null;
  } catch {
    return null;
  }
}

export function useMediaQuery(query: string): boolean {
  const subscribe = useCallback((onChange: () => void) => {
    const media = match(query);
    media?.addEventListener?.("change", onChange);
    return () => media?.removeEventListener?.("change", onChange);
  }, [query]);
  const snapshot = useCallback(() => match(query)?.matches ?? false, [query]);
  return useSyncExternalStore(subscribe, snapshot, () => false);
}
