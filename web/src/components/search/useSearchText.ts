import { useCallback, useEffect, useState } from "react";
import { libraryConfig } from "../library/useBrowse";

/** The search box's words, sent once typing rests (or at once on Enter). */
export function useSearchText() {
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  useEffect(() => {
    const trimmed = text.trim();
    if (trimmed === q) return undefined;
    const timer = setTimeout(() => setQ(trimmed), libraryConfig.searchDelayMs);
    return () => clearTimeout(timer);
  }, [text, q]);
  const submit = useCallback(() => setQ(text.trim()), [text]);
  const clear = useCallback(() => {
    setText("");
    setQ("");
  }, []);
  return { text, setText, q, submit, clear };
}

export type SearchText = ReturnType<typeof useSearchText>;
