import type { HomeGrowth } from "../../api/types";
import { GrowthSummary } from "../core/GrowthSummary";

/**
 * 「你多想到了這些」 once a unit has a completed revision: the one question she changed most, her
 * own headline, the before/after side by side (the CoRe revision's `GrowthSummary`).
 */
export function GrowthContent({ growth }: { growth: HomeGrowth }) {
  return <GrowthSummary growth={growth} />;
}
