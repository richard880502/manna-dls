import { useEffect, useState } from "react";

/**
 * Which of the sections `ids` the reader is in, for tabs that follow the scroll (個人設定, #341): the
 * last one whose top has passed a third of the way down the window, or the last one once the page is
 * scrolled to its end (a short last section never gets that high). Until she scrolls, the first.
 * `choose` marks a tab at once when it is clicked, before the scroll it starts has settled.
 */
export function useCurrentSection(ids: readonly string[]): [string, (id: string) => void] {
  const [current, setCurrent] = useState(ids[0] ?? "");
  // A string, so a new array with the same ids does not attach the listener again.
  const key = ids.join(" ");

  useEffect(() => {
    const list = key.split(" ");
    const onScroll = () => {
      const line = window.innerHeight / 3;
      const root = document.documentElement;
      const atEnd = root.scrollTop > 0 && root.scrollTop + window.innerHeight >= root.scrollHeight - 2;
      let next = list[0] ?? "";
      for (const id of list) {
        const top = document.getElementById(id)?.getBoundingClientRect().top;
        if (top === undefined) continue;
        if (top <= line || (atEnd && top < window.innerHeight)) next = id;
      }
      setCurrent(next);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, [key]);

  return [current, setCurrent];
}
