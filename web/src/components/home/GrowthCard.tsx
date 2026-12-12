import { useId } from "react";
import type { HomeGrowth } from "../../api/types";
import { Lupine } from "../shell/Lupine";
import { GrowthSummary } from "../core/GrowthSummary";

/**
 * 「你多想到了這些」: shows what she added to a unit's 單元想法 after teaching it. Until a revision
 * is completed it waits (nothing here is a score, a percentage or 進步).
 */
export function GrowthCard({ growth }: { growth: HomeGrowth | null }) {
  const id = useId();
  return (
    <section className="home-card growth-card" aria-labelledby={`${id}-title`}>
      <Lupine className="growth-lupine" />
      <h2 id={`${id}-title`}>你多想到了這些</h2>
      {growth ? (
        <GrowthSummary growth={growth} />
      ) : (
        <div className="growth-waiting">
          <p className="growth-waiting-tag">等待中</p>
          <p>教完後 3–7 天修訂單元想法，這裡就會出現前後對照。</p>
        </div>
      )}
    </section>
  );
}
