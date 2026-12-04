import { Link } from "react-router";
import type { Growth } from "../../api/types";
import { shortDate } from "../../lib/time";
import { BeforeAfter } from "./BeforeAfter";

interface GrowthSummaryProps {
  growth: Growth;
  /** Called when 看其他改動 is followed (the home page records it as research data). */
  onOpenChanges?: () => void;
}

/**
 * Body of the home page's 「你多想到了這些」 card: the teacher's own sentence, where in a lesson
 * the idea came from (only when they ticked a bookmark), and the changed answer before / after.
 * It never shows a score, a percentage or the word 進步.
 */
export function GrowthSummary({ growth, onOpenChanges }: GrowthSummaryProps) {
  return (
    <div className="growth-summary">
      <p className="growth-label">你多想到了這些・{growth.unit_title}</p>
      <p className="growth-headline">「{growth.headline}」</p>
      {growth.link && (
        <p className="growth-origin">
          <span className="growth-origin-tag">⚠️ 課堂紀錄 {shortDate(growth.link.run_date)}</span>
          <span>這個想法來自你上課時的標記</span>
          <Link to={`/runs/${growth.link.run_id}`}>回到當時課堂 →</Link>
        </p>
      )}
      <BeforeAfter before={growth.before} after={growth.after} />
      <p className="growth-more">
        <Link to={`/units/${growth.unit_id}/core?changes=1`} onClick={onOpenChanges}>
          看其他改動 →
        </Link>
      </p>
    </div>
  );
}
