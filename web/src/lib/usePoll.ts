import { useEffect, useLayoutEffect, useRef } from "react";

interface PollOptions {
  /** Changing the resource cancels the old polling cycle, even if both are active. */
  scope?: unknown;
  immediate?: boolean;
}

/** Wait until the current request settles before scheduling the next poll. */
export function usePoll(
  active: boolean,
  tick: (signal: AbortSignal) => Promise<boolean | void>,
  intervalMs: number | (() => number),
  { scope, immediate = false }: PollOptions = {},
) {
  const latest = useRef({ tick, intervalMs });
  useLayoutEffect(() => {
    latest.current = { tick, intervalMs };
  }, [tick, intervalMs]);

  useEffect(() => {
    if (!active) return;
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;

    function schedule() {
      const interval = latest.current.intervalMs;
      timer = setTimeout(() => void run(), typeof interval === "function" ? interval() : interval);
    }

    async function run() {
      if (controller.signal.aborted) return;
      try {
        if ((await latest.current.tick(controller.signal)) === false) return;
      } catch {
        // A missed poll can recover on the next tick.
      }
      if (!controller.signal.aborted) schedule();
    }

    if (immediate) void run();
    else schedule();
    return () => {
      controller.abort();
      clearTimeout(timer);
    };
  }, [active, scope, immediate]);
}
