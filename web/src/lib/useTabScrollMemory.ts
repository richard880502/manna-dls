import { useEffect, useLayoutEffect, useRef } from "react";

export function useTabScrollMemory(tab: "chat" | "sheet") {
  // Narrow screens share one page scroll between the two tabs: each tab keeps its own position.
  const tabScrolls = useRef<Partial<Record<"chat" | "sheet", number>>>({});
  const shownTab = useRef(tab);
  const lastScrollY = useRef(0);
  useEffect(() => {
    const onScroll = () => {
      lastScrollY.current = window.scrollY;
    };
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);
  useLayoutEffect(() => {
    if (shownTab.current === tab) return;
    tabScrolls.current[shownTab.current] = lastScrollY.current;
    shownTab.current = tab;
    const y = tabScrolls.current[tab];
    if (y !== undefined) {
      window.scrollTo({ top: y, behavior: "instant" });
      lastScrollY.current = y;
    }
  }, [tab]);
}
