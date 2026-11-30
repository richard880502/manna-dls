import { useEffect, useState, type RefObject } from "react";
import { whenVisible } from "./scroll";

export function useNearScreen(ref: RefObject<Element | null>, rootMargin: string, enabled: boolean) {
  const [near, setNear] = useState(() => typeof IntersectionObserver !== "function");
  useEffect(() => {
    if (!enabled || near || !ref.current) return;
    return whenVisible(ref.current, () => setNear(true), { rootMargin });
  }, [enabled, near, ref, rootMargin]);
  return near;
}
