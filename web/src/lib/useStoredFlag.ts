import { useCallback, useState } from "react";
import { readFlag, writeStored } from "./storage";

/** A local flag that still works for this visit when browser storage is unavailable. */
export function useStoredFlag(key: string, fallback: boolean): [boolean, (next: boolean) => void] {
  const [value, setValue] = useState(() => readFlag(key) ?? fallback);
  const save = useCallback((next: boolean) => {
    setValue(next);
    writeStored(key, next ? "1" : "0");
  }, [key]);
  return [value, save];
}
