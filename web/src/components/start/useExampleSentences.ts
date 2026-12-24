import { useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ExampleSentenceRequest, ExampleShelf } from "../../api/types";
import type { ExampleSearch, ExampleSubject } from "../../lib/realExamples";
import { useKeyedAsk } from "./useKeyedAsk";

/** What of the picker lasts while the page is open, also while its card is closed. */
export interface ExampleView {
  /** The shelf the teacher chose (null: none yet). */
  shelf: ExampleShelf | null;
  setShelf: (shelf: ExampleShelf) => void;
  /** Keys hidden on this page, whose rows offer 復原. A later search does not list them. */
  hidden: ReadonlySet<string>;
  setHidden: (key: string, hidden: boolean) => void;
}

/**
 * 「找例句」. An answer about a pattern since changed is dropped; one about words is kept (the
 * picker shows only the words still asked).
 */
export function useExampleSentences(subject: ExampleSubject | null, keep: (next: ExampleSearch) => void) {
  const key = subject && "pattern" in subject ? `pattern:${subject.pattern}` : "words";
  const { loading, run } = useKeyedAsk(key);
  const [shelf, setShelf] = useState<ExampleShelf | null>(null);
  const [hidden, setHiddenKeys] = useState<ReadonlySet<string>>(new Set());
  function setHidden(of: string, on: boolean) {
    setHiddenKeys((now) => {
      const next = new Set(now);
      if (on) next.add(of);
      else next.delete(of);
      return next;
    });
  }
  function ask(body: ExampleSentenceRequest) {
    const pattern = "pattern" in body ? body.pattern : null;
    return run(
      async (): Promise<ExampleSearch> => {
        try {
          const { message, groups } = await api.searchExampleSentences(body);
          return { pattern, message, groups, failed: false };
        } catch (err) {
          return { pattern, message: errorMessage(err), groups: [], failed: true };
        }
      },
      keep,
    );
  }
  const view: ExampleView = { shelf, setShelf, hidden, setHidden };
  return { loading, ask, view };
}
