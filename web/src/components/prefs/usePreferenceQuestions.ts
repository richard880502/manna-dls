import { useMemo, useState } from "react";
import { api } from "../../api/client";
import type { PreferenceQuestion } from "../../api/types";
import { academicYear, normaliseQuestions } from "../../lib/preferences";
import { useLoad } from "../../lib/useLoad";

/**
 * Survey questions from the back office; falls back to the built-in copy if the request fails.
 * `currentYear` is the 民國學年度 P1 is checked against: the server's, or this device's clock.
 */
export function usePreferenceQuestions(): { questions: PreferenceQuestion[]; loaded: boolean; currentYear: number } {
  const { data, loading } = useLoad(api.preferenceQuestions, undefined, { optional: true });
  const [deviceYear] = useState(() => academicYear());
  // normaliseQuestions gives the built-in copy for a missing or empty list.
  const questions = useMemo(() => normaliseQuestions(data?.questions), [data]);
  const serverYear = data?.current_academic_year;
  return { questions, loaded: !loading, currentYear: typeof serverYear === "number" ? serverYear : deviceYear };
}
