import { shortDate } from "../lib/time";
import { useLoad } from "../lib/useLoad";
import { useId } from "react";
import { Link, useSearchParams } from "react-router";
import { api } from "../api/client";
import type { LessonRun, SchoolClass } from "../api/types";
import { LoadError, Loading } from "../components/common";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { MetaList } from "../components/MetaList";

function RunRow({ run, showClass }: { run: LessonRun; showClass: boolean }) {
  const open = run.ended_at === null;
  const to = open ? `/runs/${run.id}` : `/runs/${run.id}/review`;
  const action = open ? "回到課堂" : run.review_completed_at ? "回顧" : "補寫";
  return (
    <li className="row">
      <div>
        <h3>
          <Link to={to}>
            {showClass && run.class_name ? `${run.class_name}　` : ""}
            {run.unit_title}　{run.lesson_title}
          </Link>
        </h3>
        <MetaList
          className="meta"
          items={[
            shortDate(run.started_at),
            `有好事 ${run.good_count} 次`,
            `有問題 ${run.stuck_count} 次`,
            open ? "上課中" : run.review_completed_at ? "已補寫" : "還沒補寫",
          ]}
        />
      </div>
      <p className="side">
        <Link
          className={`text-link${action === "回顧" ? " is-plain" : ""}`}
          to={to}
          aria-label={`${action}：${run.lesson_title} ${shortDate(run.started_at)}`}
        >
          {action}
        </Link>
      </p>
    </li>
  );
}

interface RunGroup {
  key: string;
  /** null: runs without a class. */
  name: string | null;
  runs: LessonRun[];
}

/** Past runs grouped by class: the teacher's classes in their order, then runs without a class. */
export function groupRunsByClass(runs: LessonRun[], classes: SchoolClass[]): RunGroup[] {
  const groups: RunGroup[] = [];
  const order = classes.map((c) => c.id);
  const ids = [...new Set(runs.map((r) => r.class_id).filter((id): id is number => typeof id === "number"))].sort(
    (a, b) => {
      const ia = order.indexOf(a);
      const ib = order.indexOf(b);
      return (ia < 0 ? order.length : ia) - (ib < 0 ? order.length : ib) || a - b;
    },
  );
  for (const id of ids) {
    const mine = runs.filter((r) => r.class_id === id);
    groups.push({ key: String(id), name: mine[0]?.class_name ?? "班級", runs: mine });
  }
  const none = runs.filter((r) => typeof r.class_id !== "number");
  if (none.length > 0) groups.push({ key: "none", name: null, runs: none });
  return groups;
}

/**
 * 全部上課紀錄: every lesson the teacher has taught, grouped by class, each a way into its
 * write-up or review. Lessons are started from a class (or from the lesson itself), not here;
 * each class page shows its own records, and this page also holds the ones without a class.
 */
export function RecordIndexPage() {
  useDocumentTitle("上課紀錄");
  const ids = useId();
  // 課程反思 (the sidebar): only the lessons that were taught and not yet written up.
  const [params] = useSearchParams();
  const reflectionOnly = params.get("show") === "reflection";
  const { data: runs, error: loadError, reload } = useLoad(api.listRuns);
  const { data: classes } = useLoad(api.listClasses, undefined, { optional: true });
  if (loadError) return <LoadError message={loadError} retry={reload} />;
  if (!runs) return <Loading />;

  const openRuns = reflectionOnly ? [] : runs.filter((r) => r.ended_at === null);
  const pastRuns = runs.filter((r) => r.ended_at !== null && (!reflectionOnly || r.review_completed_at === null));
  const groups = groupRunsByClass(pastRuns, classes ?? []);

  return (
    <>
      <p className="crumbs">
        <Link to="/classes">班級</Link> / 上課紀錄
      </p>
      <div className="page-head">
        <h1 id="record-heading">上課紀錄</h1>
        <p className="lead">
          上課時按「有好事」或「有問題」記下那一刻，下課後再回顧、補寫。沒有書籤或沒有補寫，都沒關係。上課從班級頁或課例頁開始。
        </p>
      </div>

      {reflectionOnly && (
        <p className="quiet-note">
          這裡只列出上完課、還沒補寫的課。補寫完就會從這裡消失。<Link to="/record">看全部上課紀錄</Link>
        </p>
      )}

      {/* #546: an empty list says where lessons start (the class page). */}
      {runs.length === 0 && (
        <div className="empty-line">
          <p>還沒有上過的課。</p>
          <p className="empty-next">
            <Link className="primary-button link-button" to="/classes">
              開始上課
            </Link>
          </p>
        </div>
      )}
      {reflectionOnly && runs.length > 0 && pastRuns.length === 0 && (
        <p className="empty-line">沒有等著補寫的課，都寫完了。</p>
      )}

      {openRuns.length > 0 && (
        <section className="section" aria-labelledby="open-runs-heading">
          <h2 id="open-runs-heading">上課中</h2>
          <ul className="rows">
            {openRuns.map((r) => (
              <RunRow key={r.id} run={r} showClass />
            ))}
          </ul>
        </section>
      )}

      {groups.map((g) => (
        <section key={g.key} className="section" aria-labelledby={`${ids}-group-${g.key}`}>
          <h2 id={`${ids}-group-${g.key}`}>{g.name ?? "沒有記在班級的課"}</h2>
          <ul className="rows">
            {g.runs.map((r) => (
              <RunRow key={r.id} run={r} showClass={false} />
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}
