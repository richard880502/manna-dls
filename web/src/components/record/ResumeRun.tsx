import { useEffect, useState } from "react";
import { Link, useLocation } from "react-router";
import { api } from "../../api/client";
import { useApp } from "../../context/AppContext";
import { isUnreachable } from "../../lib/offline";
import { listRunSnapshots, removeRunSnapshot } from "../../lib/runSnapshot";
import { isStandalone } from "../../pwa/install";

/**
 * 回到課堂, from this device's own copy. A reopened installed app starts at the home page with no
 * address bar, and offline that page cannot list the lesson in progress; this is the way back.
 * Shown only in the installed app, or while the server cannot be reached.
 */
export function ResumeRun() {
  const { pathname } = useLocation();
  const { teacherFromDevice } = useApp();
  const [, setForgotten] = useState(0);
  const shown = (teacherFromDevice || isStandalone()) && !pathname.startsWith("/runs/");
  const run = shown ? listRunSnapshots()[0] : undefined;
  const runId = run?.id;

  // The lesson may have been ended on another device: ask, and forget it if so.
  useEffect(() => {
    if (runId === undefined) return;
    let alive = true;
    const forget = () => {
      removeRunSnapshot(runId);
      if (alive) setForgotten((n) => n + 1);
    };
    api
      .getRun(runId)
      .then((detail) => {
        if (detail.ended_at !== null) forget();
      })
      .catch((err: unknown) => {
        if (!isUnreachable(err)) forget();
      });
    return () => {
      alive = false;
    };
  }, [runId, teacherFromDevice]);

  if (!run) return null;
  return (
    <p className="resume-run">
      <span>上課中：{run.lesson_title}</span>
      <Link className="primary-button link-button" to={`/runs/${run.id}`}>
        回到課堂
      </Link>
    </p>
  );
}
