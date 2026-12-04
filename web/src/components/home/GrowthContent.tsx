import type { HomeGrowth } from "../../api/types";

/**
 * 「你多想到了這些」 once a unit has a completed revision: the one question she changed most, her
 * own headline, the before/after side by side. Filled in by the CoRe revision work (#259 PR2);
 * GrowthCard shows this instead of the waiting state when `/api/home` sends `growth`.
 */
export function GrowthContent({ growth: _growth }: { growth: HomeGrowth }) {
  return null;
}
