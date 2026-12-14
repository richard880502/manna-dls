import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import { errorMessage } from "../api/client";

interface LoadOptions {
  enabled?: boolean;
  optional?: boolean;
  keepPrevious?: boolean;
}

/** Load once for a stable key and ignore responses from earlier requests. */
export function useLoad<T>(
  fetcher: () => Promise<T>,
  key: unknown = undefined,
  { enabled = true, optional = false, keepPrevious = false }: LoadOptions = {},
) {
  const [generation, setGeneration] = useState(0);
  const request = useMemo(() => ({ key, generation, enabled }), [key, generation, enabled]);
  const latest = useRef({ request, fetcher });
  useLayoutEffect(() => {
    latest.current = { request, fetcher };
  }, [request, fetcher]);

  const [state, setState] = useState<{ request: typeof request; data: T | null; error: string | null } | null>(null);
  useEffect(() => {
    if (!request.enabled) return;
    let current = true;
    function isCurrent() {
      return current && latest.current.request === request;
    }
    void Promise.resolve().then(async () => {
      if (!isCurrent()) return;
      try {
        const data = await latest.current.fetcher();
        if (isCurrent()) setState({ request, data, error: null });
      } catch (err) {
        if (isCurrent()) {
          const error = optional ? null : errorMessage(err);
          setState((previous) => ({ request, data: keepPrevious ? previous?.data ?? null : null, error }));
        }
      }
    });
    return () => { current = false; };
  }, [request, optional, keepPrevious]);

  const reload = useCallback(() => setGeneration((previous) => previous + 1), []);
  const setData = useCallback((update: SetStateAction<T | null>) => {
    if (latest.current.request !== request) return;
    setState((previous) => {
      const value = previous?.request === request || keepPrevious ? previous?.data ?? null : null;
      const data = typeof update === "function" ? (update as (data: T | null) => T | null)(value) : update;
      return { request, data, error: null };
    });
  }, [request, keepPrevious]);

  const matches = state?.request === request;
  return {
    data: matches || keepPrevious ? state?.data ?? null : null,
    error: matches ? state.error : null,
    loading: enabled && !matches,
    reload,
    setData,
  };
}

/** For page effects that coordinate several reads and cannot use a single useLoad. */
export function useLoadRetry() {
  const [loadError, setLoadError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  function retryLoad() {
    setLoadError(null);
    setAttempt((n) => n + 1);
  }
  return { loadError, setLoadError, attempt, retryLoad };
}
