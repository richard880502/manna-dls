import { useEffect, useState } from "react";
import { api } from "../../api/client";
import type { PreferenceQuestion } from "../../api/types";
import { FALLBACK_PREFERENCE_QUESTIONS, academicYear, normaliseQuestions } from "../../lib/preferences";

/**
 * Survey questions from the back office; falls back to the built-in copy if the request fails.
 * `currentYear` is the 民國學年度 P1 is checked against: the server's, or this device's clock.
 */
export function usePreferenceQuestions(): { questions: PreferenceQuestion[]; loaded: boolean; currentYear: number } {
  const [questions, setQuestions] = useState<PreferenceQuestion[]>(FALLBACK_PREFERENCE_QUESTIONS);
  const [currentYear, setCurrentYear] = useState(() => academicYear());
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    let alive = true;
    api
      .preferenceQuestions()
      .then((res) => {
        if (!alive) return;
        setQuestions(normaliseQuestions(res?.questions));
        if (typeof res?.current_academic_year === "number") setCurrentYear(res.current_academic_year);
        setLoaded(true);
      })
      .catch(() => alive && setLoaded(true));
    return () => {
      alive = false;
    };
  }, []);

  return { questions, loaded, currentYear };
}
