import { useId } from "react";
import { Link } from "react-router";
import type { Home, HomeStep, HomeStepKey } from "../../api/types";
import { useApp } from "../../context/AppContext";
import { shortDate } from "../../lib/time";
import { Icon } from "../Icon";
import { REFLECTIONS_PATH } from "../shell/Sidebar";

const STEP_LABEL: Record<HomeStepKey, string> = {
  core: "寫單元想法",
  plan: "做教案與學習單",
  record: "課堂紀錄",
  reflect: "反思",
  revise: "修訂單元想法",
};

function stepPath(key: HomeStepKey, unitId: number): string {
  switch (key) {
    case "plan":
      return `/units/${unitId}`;
    case "record":
      return "/record";
    case "reflect":
      return REFLECTIONS_PATH;
    case "revise":
      return `/units/${unitId}/core?revise=1`;
    default:
      return `/units/${unitId}/core`;
  }
}

function StepRow({ step, unitId, next }: { step: HomeStep; unitId: number; next: { hint: string } | null }) {
  const state = step.done ? "done" : next ? "next" : "todo";
  const detail = step.note ?? (step.at ? shortDate(step.at) : "");
  return (
    <li className={`unit-step is-${state}`} aria-current={next ? "step" : undefined}>
      <span className="unit-step-mark" aria-hidden="true">
        {step.done && <Icon name="check" />}
      </span>
      <Link className="unit-step-name" to={stepPath(step.key, unitId)}>
        {STEP_LABEL[step.key]}
      </Link>
      {step.done && <span className="sr-only">已完成</span>}
      {detail && step.done && <span className="unit-step-detail">{detail}</span>}
      {next && <span className="unit-step-detail is-next">下一步・{next.hint}</span>}
    </li>
  );
}

/**
 * 「最近備課」: the unit she touched last, its five steps ticked off, and the next one marked.
 * 查看更多 leads to the units list and says how many others are in progress; with none it is not
 * there.
 */
export function RecentUnit({ home }: { home: Home }) {
  const id = useId();
  const { communityEnabled } = useApp();
  const unit = home.recent_unit;
  return (
    <section className="home-card recent-unit" aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`} className="home-eyebrow">
        最近備課
      </h2>
      {!unit ? (
        <div className="empty-line">
          <p>還沒有單元。</p>
          {/* #313 B: an empty home says where to start. */}
          <p className="empty-next">
            <Link to="/units">建立第一個單元</Link>
            {communityEnabled && <Link to="/community">看看社群分享的學習單</Link>}
          </p>
        </div>
      ) : (
        <>
          <p className="recent-updated">{shortDate(unit.updated_at)} 更新</p>
          <h3 className="recent-title">
            <Link to={`/units/${unit.id}`}>{unit.title}</Link>
            <span className="recent-progress">
              <span className="sr-only">做完 </span>
              {unit.done} / {unit.steps.length}
              <span className="sr-only"> 個步驟</span>
            </span>
          </h3>
          <ol className="unit-steps">
            {unit.steps.map((step) => (
              <StepRow
                key={step.key}
                step={step}
                unitId={unit.id}
                next={unit.next?.key === step.key ? unit.next : null}
              />
            ))}
          </ol>
          {home.other_units_in_progress > 0 && (
            <p className="recent-more">
              <Link className="text-link" to="/units">
                查看更多（另有 {home.other_units_in_progress} 個單元進行中）
              </Link>
            </p>
          )}
        </>
      )}
    </section>
  );
}
