import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../api/client";

type ActionResult<T> = { ok: true; value: T } | { ok: false; error: string | null };

interface ActionOptions {
  keepBusyOnSuccess?: boolean;
  onStart?: () => void;
}

export function useAction() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(false);
  const active = useRef<AbortController | null>(null);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      active.current?.abort();
      active.current = null;
    };
  }, []);

  const run = useCallback(async <T,>(
    work: (signal: AbortSignal) => Promise<T>,
    { keepBusyOnSuccess = false, onStart }: ActionOptions = {},
  ): Promise<ActionResult<T>> => {
    if (!mounted.current || active.current) return { ok: false, error: null };
    const controller = new AbortController();
    active.current = controller;
    setBusy(true);
    setError(null);
    let keepBusy = false;
    try {
      onStart?.();
      const value = await work(controller.signal);
      if (controller.signal.aborted) return { ok: false, error: null };
      keepBusy = keepBusyOnSuccess;
      return { ok: true, value };
    } catch (err) {
      if (controller.signal.aborted) return { ok: false, error: null };
      const message = errorMessage(err);
      setError(message);
      return { ok: false, error: message };
    } finally {
      if (!controller.signal.aborted && !keepBusy) {
        active.current = null;
        setBusy(false);
      }
    }
  }, []);

  return { busy, error, setError, run };
}
