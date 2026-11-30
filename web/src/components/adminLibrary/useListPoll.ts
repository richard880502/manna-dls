import { usePoll } from "../../lib/usePoll";
import { adminLibraryConfig } from "./prefill";

/** Keep an admin list current while OCR or template extraction is running. */
export function useListPoll<T>(active: boolean, load: () => Promise<{ items: T[] }>, apply: (items: T[]) => void) {
  usePoll(active, async (signal) => {
    const { items } = await load();
    if (!signal.aborted) apply(items);
  }, () => adminLibraryConfig.pollMs);
}
