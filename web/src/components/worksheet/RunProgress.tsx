import { useNow } from "../../lib/useNow";
import type { WorksheetState, WsJob } from "../../api/types";
import {
  STEP_LABEL,
} from "../../lib/worksheet";
import { AiContextPanel } from "../AiContextPanel";
import { RunProgressPanel, useRunPanel } from "../RunProgress";
import { PROGRESS_WORDS } from "../../lib/progress";
import { MannaWorking } from "../common";

/** What each step of a run is doing; the teacher can leave and come back. */
export function ProgressPanel({ jobs }: { jobs: WsJob[] }) {
  const [now] = useNow(true);
  const started = jobs
    .map((j) => (j.started_at ? new Date(j.started_at).getTime() : NaN))
    .filter((t) => !Number.isNaN(t))
    .sort((a, b) => a - b)[0];
  const elapsed = started ? Math.max(0, Math.round((now - started) / 1000)) : 0;

  return (
    <div className="manna-well manna-progress ws-progress">
      {/* The live region is the step list (and its title); the ticking seconds below stay out of it. */}
      <div role="status" aria-label="產生進度">
        <MannaWorking announce={false}>
          Manna 正在產生
        </MannaWorking>
        <ol className="ws-steps">
          {jobs.map((job) => (
            <li key={job.id} className={`is-${job.status}`}>
              <span className="ws-step-name">{STEP_LABEL[job.step]}</span>
              <span className="ws-step-state">{jobStateText(job)}</span>
            </li>
          ))}
        </ol>
      </div>
      <p className="why">
        已經 {elapsed} 秒。每一步通常要 15 到 110 秒。{PROGRESS_WORDS.leaveNote}
      </p>
    </div>
  );
}

/**
 * While a run goes on: its steps (「進度」, docs/API.md「產生進度」), which stay a moment once done
 * and stay when a step failed. A run without steps (an older server or run) shows the job rows as
 * before; a closed panel leaves a working line while the run goes on.
 */
export function WorksheetRunProgress({
  state,
  onCancelled,
}: {
  state: Pick<WorksheetState, "id" | "jobs" | "running" | "progress">;
  onCancelled?: () => void;
}) {
  const progress = state.progress ?? null;
  const runNo = state.jobs[0]?.run_no;
  const panel = useRunPanel(progress, runNo === undefined ? null : `${state.id}:${runNo}`);
  if (!progress) return state.running ? <ProgressPanel jobs={state.jobs} /> : null;
  if (panel.visible) return <RunProgressPanel progress={progress} onClose={panel.close} onCancelled={onCancelled} className="ws-progress" leaveNote />;
  return state.running ? (
    <MannaWorking className="manna-label ws-progress">
      {PROGRESS_WORDS.stillWorking}
    </MannaWorking>
  ) : null;
}

export function jobStateText(job: WsJob): string {
  if (job.status === "queued") return "排隊中";
  if (job.status === "running") return `進行中${job.phase ? `：${job.phase}` : ""}`;
  if (job.outcome === "shown") return "完成";
  if (job.outcome === "skipped") return `略過${job.message ? `：${job.message}` : ""}`;
  return `沒有成功${job.message ? `：${job.message}` : ""}`;
}

/** After a run: the steps that did not make it, said plainly. Nothing here blocks editing. */
export function RunOutcome({ jobs, context: withContext = true }: { jobs: WsJob[]; context?: boolean }) {
  const failed = jobs.filter((j) => j.status === "done" && j.outcome !== "shown" && j.outcome !== "skipped");
  // 「Manna 已帶入的資訊」: the workspace keeps it in its ⓘ (`context={false}`).
  const context = withContext ? (jobs.find((j) => j.context.length > 0)?.context ?? []) : [];
  if (failed.length === 0 && context.length === 0) return null;
  return (
    <div className="ws-run-outcome">
      {failed.length > 0 && (
        <ul className="ws-failed" aria-label="沒有成功的步驟">
          {failed.map((j) => (
            <li key={j.id}>
              {STEP_LABEL[j.step]}沒有成功{j.message ? `：${j.message}` : "。"}
              {j.step === "differentiate" ? "可以再按一次「差異化學習單」。" : "你可以自己寫，或按那一區塊的「重新產生」。"}
            </li>
          ))}
        </ul>
      )}
      {context.length > 0 && <AiContextPanel items={context} />}
    </div>
  );
}
