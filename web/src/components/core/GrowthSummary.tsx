import { Link } from "react-router";
import type { Growth } from "../../api/types";
import { shortDate } from "../../lib/time";
import { BeforeAfter } from "./BeforeAfter";

interface GrowthSummaryProps {
  growth: Growth;
}

/**
 * Body of the home page's 「你多想到了這些」 card: the teacher's own sentence, where in a lesson
 * the idea came from (only when they ticked a bookmark), and the changed answer before / after.
 * 看其他改動 opens the changes page with `from=home`, which is how `home_growth_opened` is logged.
 * It never shows a score, a percentage or the word 進步.
 */
export function GrowthSummary({ growth }: GrowthSummaryProps) {
  return (
    <div className="growth-summary">
      <p className="growth-label">你多想到了這些・{growth.unit_title}</p>
      <p className="growth-headline">「{growth.headline}」</p>
      {growth.link && (
        <p className="growth-origin">
          <span className="growth-origin-tag">⚠️ 課堂紀錄 {shortDate(growth.link.run_date)}</span>
          <span>這個想法來自你上課時的標記</span>
          <Link to={`/runs/${growth.link.run_id}/review`}>回到當時課堂 →</Link>
        </p>
      )}
      <BeforeAfter before={growth.before} after={growth.after} />
      <p className="growth-more">
        {/* `from=home`: the changes page tells the server it was opened from here (home_growth_opened). */}
        <Link to={`/units/${growth.unit_id}/core?changes=1&from=home`}>
          看其他改動 →
        </Link>
      </p>
    </div>
  );
}
