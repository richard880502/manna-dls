import { REMOTE_KEY, readJson, writeJson, writeStored } from "../lib/storage";
import { runEndedAt } from "../lib/runs";
import { useNow } from "../lib/useNow";
import { usePoll } from "../lib/usePoll";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { ApiError, errorMessage, remoteApi } from "../api/client";
import type { DeviceType, RecordOp, RemoteRun } from "../api/types";
import { DemoBanner, ErrorText, Loading, Notice } from "../components/common";
import { SyncStatus } from "../components/record/EventControls";
import { TapPad } from "../components/record/TapPad";
import { detectDeviceType, useRecordSync } from "../lib/recordQueue";
import { useTapper } from "../lib/useTapper";
import { useDocumentTitle } from "../lib/useDocumentTitle";

const REMOTE_POLL_MS = 30_000;

export interface RemoteSession {
  token: string;
  run_id: number;
  lesson_title: string;
  auto_end_at?: string | null;
}

/** Only used while localStorage refuses writes. */
let memorySession: RemoteSession | null = null;

export function loadRemoteSession(): RemoteSession | null {
  const value = readJson(REMOTE_KEY, "local", memorySession);
  if (!value || typeof value !== "object") return null;
  const session = value as Partial<RemoteSession>;
  return typeof session.token === "string" && typeof session.run_id === "number"
    ? { token: session.token, run_id: session.run_id, lesson_title: session.lesson_title ?? "", auto_end_at: typeof session.auto_end_at === "string" ? session.auto_end_at : null }
    : null;
}

function saveRemoteSession(session: RemoteSession | null): void {
  const saved = session === null ? writeStored(REMOTE_KEY, null) : writeJson(REMOTE_KEY, session);
  memorySession = saved ? null : session;
}

/** Reads `#pair=<code>` from the QR link. */
export function pairingCodeFromHash(hash: string): string | null {
  const m = /(?:^#|&)pair=([^&]+)/.exec(hash);
  if (!m?.[1]) return null;
  try {
    return decodeURIComponent(m[1]);
  } catch {
    return null;
  }
}

function RemoteShell({ title, children }: { title: string; children: ReactNode }) {
  return (
    <>
      <DemoBanner />
      <main className="remote-shell">
        <header className="remote-head">
          <div className="brand-mark star-mascot" aria-hidden="true">
            <span className="star" />
          </div>
          <div>
            <strong>Manna 遙控器</strong>
            <span>{title}</span>
          </div>
        </header>
        {children}
      </main>
    </>
  );
}

function RemoteConsole({
  session,
  deviceType,
  onExpired,
}: {
  session: RemoteSession;
  deviceType: DeviceType;
  onExpired: (message: string) => void;
}) {
  const send = useCallback((ops: RecordOp[]) => remoteApi.sync(session.token, ops), [session.token]);
  const [state, sync] = useRecordSync(`remote:${session.run_id}`, send);
  const tapper = useTapper(sync, state.events, deviceType);
  const [run, setRun] = useState<RemoteRun | null>(null);

  usePoll(true, async (signal) => {
    const stamp = sync.nextStamp();
    try {
      const next = await remoteApi.getRun(session.token);
      if (signal.aborted) return false;
      setRun(next);
      if (next.auto_end_at !== undefined && next.auto_end_at !== session.auto_end_at) {
        saveRemoteSession({ ...session, auto_end_at: next.auto_end_at });
      }
      sync.setServerEvents(next.events, next.ended_at, stamp);
    } catch (err) {
      if (!signal.aborted && err instanceof ApiError && err.status === 401) {
        onExpired(err.message);
        return false;
      }
    }
  }, REMOTE_POLL_MS, { immediate: true, scope: session.token });

  const clock = { ended_at: state.endedAt ?? run?.ended_at, auto_end_at: run?.auto_end_at ?? session.auto_end_at };
  const [now] = useNow(!clock.ended_at && Boolean(clock.auto_end_at));
  const ended = runEndedAt(clock, now) !== null;

  return (
    <RemoteShell title={run?.lesson_title || session.lesson_title}>
      {ended ? (
        <Notice tone="info">本節課已結束。課後請在電腦上補寫書籤。</Notice>
      ) : (
        <TapPad onTap={(p) => { if (!runEndedAt(clock, Date.now())) tapper.tap(p); }} onUndo={tapper.undo} lastEvent={tapper.lastEvent} />
      )}
      <SyncStatus state={state} onRetry={() => void sync.retry()} />
      <p className="remote-count">這個遙控器已記錄 {state.events.length} 筆</p>
      <p className="field-hint">
        遙控器只能新增書籤、復原自己按的書籤；修改與補寫請在電腦上進行。建議把這個網頁「加入主畫面」：Safari
        久未使用會清除暫存，沒網路時書籤會先存在手機。
      </p>
    </RemoteShell>
  );
}

/** /remote — the phone remote opened from the QR code. No teacher login. */
export function RemotePage() {
  useDocumentTitle("Manna 遙控器");
  const deviceType = useMemo(() => detectDeviceType(), []);
  const [code] = useState(() => pairingCodeFromHash(window.location.hash));
  const [session, setSession] = useState<RemoteSession | null>(() => (code ? null : loadRemoteSession()));
  const [pairing, setPairing] = useState(code !== null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!code) return;
    // Drop the one-time code from the address bar and history.
    try {
      window.history.replaceState(null, "", window.location.pathname + window.location.search);
    } catch {
      // ignore
    }
    let alive = true;
    remoteApi
      .pair(code, deviceType)
      .then((res) => {
        const s = { token: res.token, run_id: res.run.run_id, lesson_title: res.run.lesson_title, auto_end_at: res.run.auto_end_at };
        saveRemoteSession(s);
        if (alive) setSession(s);
      })
      .catch((err: unknown) => {
        if (alive) {
          setError(errorMessage(err));
          setSession(loadRemoteSession());
        }
      })
      .finally(() => {
        if (alive) setPairing(false);
      });
    return () => {
      alive = false;
    };
  }, [code, deviceType]);

  const onExpired = useCallback((message: string) => {
    saveRemoteSession(null);
    setSession(null);
    setError(message);
  }, []);

  if (pairing) {
    return (
      <RemoteShell title="配對中">
        <Loading label="正在配對這支手機…" />
      </RemoteShell>
    );
  }
  if (!session) {
    return (
      <RemoteShell title="尚未配對">
        <ErrorText message={error} />
        <p>請在電腦的上課畫面按「用手機當遙控器」，再用相機掃描 QR Code。</p>
      </RemoteShell>
    );
  }
  return <RemoteConsole key={session.token} session={session} deviceType={deviceType} onExpired={onExpired} />;
}
