import { api, errorMessage } from "../../api/client";
import type { ExamSentenceRequest } from "../../api/types";
import type { ExamSearch, ExamSubject } from "../../lib/realExamples";
import { useKeyedAsk } from "./useKeyedAsk";

/**
 * 「找歷屆試題」. An answer about a pattern since changed is dropped; one about words is kept (the
 * picker shows only the words still asked).
 */
export function useExamSentences(subject: ExamSubject | null, keep: (next: ExamSearch) => void) {
  const key = subject && "pattern" in subject ? `pattern:${subject.pattern}` : "words";
  const { loading, run } = useKeyedAsk(key);
  function ask(body: ExamSentenceRequest) {
    const pattern = "pattern" in body ? body.pattern : null;
    return run(async (): Promise<ExamSearch> => {
      try {
        const { message, groups } = await api.searchExamSentences(body);
        return { pattern, message, groups, failed: false };
      } catch (err) {
        return { pattern, message: errorMessage(err), groups: [], failed: true };
      }
    }, keep);
  }
  return { loading, ask };
}
