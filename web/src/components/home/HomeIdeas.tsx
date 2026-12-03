import { useId } from "react";
import { Link } from "react-router";
import type { Unit } from "../../api/types";
import { Loading } from "../common";
import { IDEAS_HINT, ideasProgress } from "../unit/UnitIdeas";

const SHOWN = 3;

/** The units list as the home page loaded it (once, for here and for the unit picker). */
export interface UnitsLoad {
  data: Unit[] | null;
  error: string | null;
  reload: () => void;
}

/** The units, the one worked on last first. */
export function byActivity(units: Unit[]): Unit[] {
  return [...units].sort((a, b) => Date.parse(b.last_activity_at) - Date.parse(a.last_activity_at) || b.id - a.id);
}

/**
 * 單元想法 (CoRe) on the home page: how far each of the units worked on last has got, with the way
 * straight to its eight questions. It reads the units list only: opening a unit's CoRe would
 * create its first empty version.
 */
export function HomeIdeas({ load }: { load: UnitsLoad }) {
  const id = useId();
  const { data: units, error, reload } = load;
  return (
    <section className="home-ideas" aria-labelledby={`${id}-title`}>
      <div className="head-row">
        <h2 id={`${id}-title`}>
          單元想法 <small className="en">CoRe</small>
        </h2>
        {units && units.length > SHOWN && (
          <Link className="text-link is-plain" to="/units">
            全部單元
          </Link>
        )}
      </div>
      <p className="quiet-note">{IDEAS_HINT}</p>
      {!units && !error && <Loading />}
      {error && (
        <p className="quiet-note">
          單元沒有讀到。
          <button type="button" className="text-link" onClick={reload}>
            再試一次
          </button>
        </p>
      )}
      {units && units.length === 0 && (
        <p className="empty-line">
          還沒有單元。<Link to="/units">到備課庫新增單元</Link>
        </p>
      )}
      {units && units.length > 0 && (
        <ul className="rows is-compact" aria-label="最近的單元">
          {byActivity(units)
            .slice(0, SHOWN)
            .map((unit) => {
              const verb = unit.core_filled === 0 ? "開始寫" : "繼續寫";
              return (
                <li key={unit.id} className="row">
                  <div>
                    <h3>
                      <Link to={`/units/${unit.id}`}>{unit.title}</Link>
                    </h3>
                    <p className="meta">{ideasProgress(unit.core_filled)}</p>
                  </div>
                  <div className="side">
                    <Link
                      className="text-link"
                      to={`/units/${unit.id}/core`}
                      aria-label={`${verb}「${unit.title}」的單元想法`}
                    >
                      {verb}
                    </Link>
                  </div>
                </li>
              );
            })}
        </ul>
      )}
    </section>
  );
}
