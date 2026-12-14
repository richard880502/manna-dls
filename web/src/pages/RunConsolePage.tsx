import { useLoadRetry } from "../lib/useLoad";
import { clock } from "../lib/time";
import { useNow } from "../lib/useNow";
import { usePoll } from "../lib/usePoll";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { ApiError, api, errorMessage } from "../api/client";
import type { Polarity, RunDetail } from "../api/types";
import { ErrorText, LoadError, Loading, Notice } from "../components/common";
import { TopBarSlot } from "../components/Layout";
import { EventControls, SyncStatus } from "../components/record/EventControls";
import { InstallHint } from "../components/record/InstallHint";
import { NoteField } from "../components/record/NoteField";
import { PipControl } from "../components/record/PipControl";
import { QrPanel, logQrOpened } from "../components/record/QrPanel";
import { PolarityIcon } from "../components/record/RecordIcons";
import { RunSummary } from "../components/record/RunSummary";
import { TapPad } from "../components/record/TapPad";
import { POLARITY_LABELS } from "../lib/labels";
import { isUnreachable } from "../lib/offline";
import { detectDeviceType, editOp, removeOp, useRecordSync } from "../lib/recordQueue";
import { loadRunSnapshot, removeRunSnapshot, saveRunSnapshot } from "../lib/runSnapshot";
import { runEndedAt, runQueueScope, runTime } from "../lib/runs";
import { logScaffold } from "../lib/scaffold";
import { useTapper } from "../lib/useTapper";
import { useDocumentTitle } from "../lib/useDocumentTitle";
import { MetaList } from "../components/MetaList";

/** The console re-reads the run this often while class is on (bookmarks from a paired phone). */
const RUN_POLL_MS = 20_000;

/**
 * 上課中 (the in-class console, docs/design/overhaul/console.html) for one open run. While class
 * is on, the top bar shows only 「上課中」 and 「結束本節課」; the page is the clock, the two big
 * buttons and what has been marked so far.
 */
export function RunConsolePage() {
  const runId = Number(useParams().runId);
  const navigate = useNavigate();
  const [fetched, setFetched] = useState<RunDetail | null>(null);
  // What this device saw last time is on screen until the server answers, so a weak or missing
  // network never hides the two buttons.
  const saved = useMemo(() => loadRunSnapshot(runId), [runId]);
  const detail = fetched?.id === runId ? fetched : saved;
  useDocumentTitle(detail?.lesson_title ?? "上課");
  const { loadError, setLoadError, attempt, retryLoad } = useLoadRetry();
  /** The server could not be reached, so the page shows what this device saw last. */
  const [unreached, setUnreached] = useState(false);
  const send = useCallback((ops: Parameters<typeof api.syncRunEvents>[1]) => api.syncRunEvents(runId, ops), [runId]);
  const [state, sync] = useRecordSync(runQueueScope(runId), send);
  const deviceType = useMemo(() => detectDeviceType(), []);
  const tapper = useTapper(sync, state.events, deviceType);
  const [showQr, setShowQr] = useState(false);
  const [confirmEnd, setConfirmEnd] = useState(false);
  const [ending, setEnding] = useState(false);
  const [endError, setEndError] = useState<string | null>(null);
  const shownLogged = useRef(false);
  const usedLogged = useRef(false);
  const qrLogged = useRef(false);

  const refresh = useCallback((signal?: AbortSignal) => {
    const stamp = sync.nextStamp();
    return api.getRun(runId).then((d) => {
      if (signal?.aborted) return;
      setFetched(d);
      setUnreached(false);
      sync.setServerEvents(d.events, d.ended_at, stamp);
    });
  }, [runId, sync]);

  useEffect(() => {
    const controller = new AbortController();
    if (saved) sync.setSavedEvents(saved.events, saved.ended_at);
    refresh(controller.signal).catch((err: unknown) => {
      if (controller.signal.aborted) return;
      if (saved && isUnreachable(err)) {
        setUnreached(true);
        return;
      }
      if (err instanceof ApiError && (err.status === 403 || err.status === 404)) removeRunSnapshot(runId);
      setLoadError(errorMessage(err));
    });
    return () => controller.abort();
  }, [refresh, runId, saved, sync, attempt, setLoadError]);

  useEffect(() => {
    const server = sync.confirmed();
    if (server && detail?.id === runId) saveRunSnapshot({ ...detail, ...server });
  }, [detail, state, runId, sync]);

  const confirmedEnd = state.endedAt ?? detail?.ended_at ?? null;
  const [now, refreshNow] = useNow(detail !== null && confirmedEnd === null);
  const endedAt = confirmedEnd ?? (detail && runEndedAt(detail, now));
  const open = detail !== null && endedAt === null;
  usePoll(detail !== null && confirmedEnd === null, refresh, RUN_POLL_MS, { scope: runId });

  useEffect(() => {
    window.addEventListener("focus", refreshNow);
    document.addEventListener("visibilitychange", refreshNow);
    return () => {
      window.removeEventListener("focus", refreshNow);
      document.removeEventListener("visibilitychange", refreshNow);
    };
  }, [refreshNow]);
  useEffect(() => {
    if (!endedAt || confirmedEnd) return;
    const confirmExpiry = () => void refresh().catch(() => undefined);
    confirmExpiry();
    window.addEventListener("online", confirmExpiry);
    return () => window.removeEventListener("online", confirmExpiry);
  }, [confirmedEnd, endedAt, refresh]);
  useEffect(() => {
    const deadline = detail?.auto_end_at;
    if (deadline && confirmedEnd && Date.parse(confirmedEnd) === Date.parse(deadline)
        && state.pending === 0 && !state.syncing) {
      void navigate(`/runs/${runId}/review`, { replace: true });
    }
  }, [confirmedEnd, detail?.auto_end_at, navigate, runId, state.pending, state.syncing]);

  useEffect(() => {
    if (open && !shownLogged.current) {
      shownLogged.current = true;
      logScaffold("SC-RECORD", "show");
    }
  }, [open]);

  const tap = (polarity: Polarity, via?: "console" | "pip") => {
    if (!detail || confirmedEnd || runEndedAt(detail, Date.now())) return;
    tapper.tap(polarity, via);
    if (!usedLogged.current) {
      usedLogged.current = true;
      logScaffold("SC-RECORD", "use", { trigger: via ?? "console" });
    }
  };

  async function endRun() {
    setEnding(true);
    setEndError(null);
    await sync.flush().catch(() => undefined);
    try {
      await api.endRun(runId);
      removeRunSnapshot(runId);
      navigate(`/runs/${runId}/review`);
    } catch (err) {
      setEndError(`${errorMessage(err)} 書籤都還保存在這台裝置，連上網路後再按一次。`);
      setEnding(false);
    }
  }

  if (loadError) return <LoadError message={loadError} retry={retryLoad} />;
  if (!detail) return <Loading />;

  const context = [detail.class_name, detail.unit_title];

  if (!open) {
    return (
      <section aria-labelledby="run-heading">
        <p className="crumbs">
          {detail.class_id ? (
            <>
              <Link to="/classes">班級</Link> / <Link to={`/classes/${detail.class_id}`}>{detail.class_name}</Link>
            </>
          ) : (
            <Link to="/record">課堂紀錄</Link>
          )}{" "}
          / <Link to={`/lessons/${detail.lesson_id}`}>{detail.lesson_title}</Link>
        </p>
        <div className="page-head">
          <h1 id="run-heading" tabIndex={-1}>{detail.lesson_title}</h1>
          <MetaList className="lead" items={context} />
        </div>
        <Notice tone="info">
          這節課已在 {clock(endedAt)} 下課。書籤可以在回顧頁補寫或更正。{" "}
          <Link to={`/runs/${runId}/review`}>前往課後補寫</Link>
        </Notice>
        <SyncStatus state={state} onRetry={() => void sync.retry()} />
        {endedAt && (
          <RunSummary events={state.events} startedAt={detail.started_at} endedAt={endedAt} reviewPath={`/runs/${runId}/review`} />
        )}
      </section>
    );
  }

  const events = state.events;

  return (
    <section aria-labelledby="run-heading">
      <TopBarSlot>
        <span className="top-status">上課中，{state.pending === 0 ? "已同步" : `${state.pending} 筆待同步`}</span>
        <button
          type="button"
          className="text-link is-plain top-exit"
          aria-expanded={confirmEnd}
          onClick={() => setConfirmEnd(true)}
        >
          下課
        </button>
      </TopBarSlot>

      {confirmEnd && (
        <div className="notice notice-info end-confirm" role="group" aria-label="結束本節課">
          <p>確定結束本節課？結束後會到課後補寫，書籤都會留著。</p>
          <div className="button-row">
            <button type="button" className="secondary-button" onClick={() => void endRun()} disabled={ending}>
              {ending ? "結束中…" : "確定結束並回顧"}
            </button>
            <button type="button" className="text-link is-plain" onClick={() => setConfirmEnd(false)} disabled={ending}>
              繼續上課
            </button>
          </div>
          <ErrorText message={endError} />
        </div>
      )}

      <div className="console-top">
        <div>
          <MetaList className="quiet-note" items={context} />
          <h1 id="run-heading" tabIndex={-1}>{detail.lesson_title}</h1>
        </div>
        <time className="clock" aria-label="已上課時間">
          {runTime(now - Date.parse(detail.started_at))}
        </time>
      </div>

      <TapPad onTap={(p) => tap(p)} onUndo={tapper.undo} lastEvent={tapper.lastEvent} startedAt={detail.started_at} />
      {/* Below the buttons: a status that appears on each tap must not move them under her thumb. */}
      <SyncStatus state={state} onRetry={() => void sync.retry()} />
      {unreached && (
        <p className="quiet-note" role="status">
          目前連不上伺服器，畫面是這台裝置上次看到的內容；按下的紀錄會先存在這裡。
        </p>
      )}
      <NoteField target={tapper.noteTarget} onCommit={tapper.commitNote} />

      <section className="console-log" aria-labelledby="log-heading">
        <div className="head-row">
          <h2 id="log-heading">{events.length === 0 ? "這節課還沒有記錄" : `這節課記了 ${events.length} 次`}</h2>
          <div className="record-tools">
            <button
              type="button"
              className="text-link is-plain"
              aria-expanded={showQr}
              onClick={() => {
                setShowQr((v) => !v);
                if (!qrLogged.current) {
                  qrLogged.current = true;
                  logQrOpened();
                }
              }}
            >
              {showQr ? "收起手機遙控" : "用手機當遙控器"}
            </button>
            <PipControl>
              <strong className="pip-title">{detail.lesson_title}</strong>
              <TapPad compact onTap={(p) => tap(p, "pip")} onUndo={tapper.undo} lastEvent={tapper.lastEvent} startedAt={detail.started_at} />
              <small className="pip-sync">{state.pending === 0 ? "全部已同步" : `${state.pending} 筆待同步`}</small>
            </PipControl>
          </div>
        </div>

        {showQr && <QrPanel runId={runId} remotes={detail.remotes} onChanged={() => void refresh().catch(() => undefined)} />}

        {events.length === 0 ? (
          <p className="empty-line">還沒有書籤。沒有書籤也沒關係。</p>
        ) : (
          <ol className="live-log record-log">
            {[...events].reverse().map((ev) => {
              const offset = runTime(Date.parse(ev.device_ts) - Date.parse(detail.started_at));
              return (
                <li key={ev.device_event_id} aria-label={`${offset} ${POLARITY_LABELS[ev.polarity]}`}>
                  <time>{offset}</time>
                  <div className="event-main">
                    <span className={`record-pill record-pill-${ev.polarity}`}>
                      <PolarityIcon polarity={ev.polarity} size={16} />
                      {POLARITY_LABELS[ev.polarity]}
                    </span>
                    {ev.note && <span className="record-note">{ev.note}</span>}
                    {ev.pending && <span className="pending-tag">待同步</span>}
                  </div>
                  <EventControls
                    event={ev}
                    onEdit={(change) => sync.enqueue(editOp(ev.device_event_id, change))}
                    onDelete={() => sync.enqueue(removeOp("delete", ev.device_event_id))}
                  />
                </li>
              );
            })}
          </ol>
        )}
        <p className="quiet-note console-foot">
          現在按一下就好，細節下課後再補寫。上課中不會呼叫 AI，也不錄音、不拍照。只記錄整體課堂觀察。書籤先存在這台裝置，下課後請連上網路、打開
          Manna 讓它傳完。
        </p>
        <InstallHint />
      </section>
    </section>
  );
}
