import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { ComposeAdaptation, WsBlock } from "../../api/types";
import { usePoll } from "../../lib/usePoll";
import { ErrorText, MannaWorking } from "../common";

/** How often the adaptation is asked for while it runs. Tests shorten it. */
export const adaptConfig = { pollMs: 2000 };

const dismissKey = (worksheetId: number) => `manna.adapt.dismissed.${worksheetId}`;

function wasDismissed(worksheetId: number): boolean {
  try {
    return window.localStorage.getItem(dismissKey(worksheetId)) === "1";
  } catch {
    return false;
  }
}

/** A changed count means a block was written (or failed): the worksheet on the page is stale. */
const progressOf = (a: ComposeAdaptation) => `${a.adjusted}/${a.failed}/${a.skipped}/${a.pending}/${a.finished}`;

/**
 * 請 Manna 配合新課文調整: where a composed worksheet stands while Manna rewrites its blocks one
 * by one (each result is written into the worksheet by the server), and how it ended. Calls
 * `onProgress` whenever a block was applied or failed, so the page loads the worksheet again.
 * Nothing is shown for a worksheet that was not composed that way.
 */
export function useComposeAdaptation(worksheetId: number | null, onProgress: () => void) {
  const [adaptation, setAdaptation] = useState<ComposeAdaptation | null>(null);
  const seen = useRef<{ id: number; key: string } | null>(null);
  const notify = useRef(onProgress);
  useEffect(() => {
    notify.current = onProgress;
  });

  const take = useCallback(
    (next: ComposeAdaptation | null) => {
      setAdaptation(next);
      if (worksheetId === null || !next) return;
      const key = progressOf(next);
      const before = seen.current;
      seen.current = { id: worksheetId, key };
      // The first look only learns where things stand.
      if (before && before.id === worksheetId && before.key !== key) notify.current();
    },
    [worksheetId],
  );

  useEffect(() => {
    if (worksheetId === null) return undefined;
    let current = true;
    api
      .composeAdaptation(worksheetId)
      .then((a) => current && take(a))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [worksheetId, take]);

  // Asking also starts the next block on the server when nothing else did.
  usePoll(
    worksheetId !== null && adaptation !== null && !adaptation.finished,
    async (signal) => {
      if (worksheetId === null) return false;
      const next = await api.composeAdaptation(worksheetId);
      if (!signal.aborted) take(next);
      return next !== null && !next.finished;
    },
    () => adaptConfig.pollMs,
    { scope: worksheetId },
  );

  const refresh = useCallback(async () => {
    if (worksheetId !== null) take(await api.composeAdaptation(worksheetId));
  }, [worksheetId, take]);

  return { adaptation, refresh, adapting: adaptation !== null && !adaptation.finished };
}

/** 「Manna 正在配合新課文調整：已完成 2／5 區…」 with 停止調整, and the summary when it ended. */
export function AdaptBanner({
  worksheetId,
  adaptation,
  blocks,
  onChange,
}: {
  worksheetId: number;
  adaptation: ComposeAdaptation | null;
  blocks: WsBlock[];
  /** The adaptation changed (stopped): read it again. */
  onChange: () => Promise<void>;
}) {
  const [dismissed, setDismissed] = useState(() => wasDismissed(worksheetId));
  const [error, setError] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  if (!adaptation || (adaptation.finished && dismissed)) return null;

  const done = adaptation.adjusted + adaptation.failed + adaptation.skipped;
  if (!adaptation.finished) {
    const stopped = adaptation.status === "cancelled";
    return (
      <div className="ws-adapt-banner" lang="zh-Hant">
        <MannaWorking className="manna-label prep-working">
          {stopped
            ? "已停止調整，正在等目前這一區完成…"
            : `Manna 正在配合新課文調整：已完成 ${done}／${adaptation.total} 區…`}
        </MannaWorking>
        {!stopped && (
          <button
            type="button"
            className="secondary-button small-button"
            disabled={stopping}
            onClick={async () => {
              setStopping(true);
              setError(null);
              try {
                await api.cancelComposeAdaptation(worksheetId);
                await onChange();
              } catch (e) {
                setError(errorMessage(e));
              } finally {
                setStopping(false);
              }
            }}
          >
            停止調整
          </button>
        )}
        <ErrorText message={error} />
      </div>
    );
  }

  const nameOf = (id: string) => {
    const title = blocks.find((b) => b.id === id)?.title.trim();
    return title ? `「${title}」` : "有一區";
  };
  const failed = adaptation.failed_block_ids.map(nameOf).join("、");
  const dismiss = () => {
    setDismissed(true);
    try {
      window.localStorage.setItem(dismissKey(worksheetId), "1");
    } catch {
      // The notice just shows again next time.
    }
  };
  return (
    <div className="ws-adapt-banner is-done" role="status" lang="zh-Hant">
      <p>
        已調整 {adaptation.adjusted} 區
        {adaptation.status === "cancelled" ? "（你停止了調整）" : ""}。
        {adaptation.failed > 0 &&
          `${failed}沒有成功，仍是原本的內容，可以按「改這一區」再試。`}
        {adaptation.skipped > 0 && `另有 ${adaptation.skipped} 區沒有調整。`}
        想看調整前的樣子，可以在版本紀錄找到合成時的版本。
      </p>
      <button type="button" className="text-link is-plain" onClick={dismiss}>
        知道了
      </button>
    </div>
  );
}
