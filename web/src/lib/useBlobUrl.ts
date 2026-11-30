import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

/** A single object URL for the active resource. Changes of key release the old URL. */
export function useBlobUrl(key: string | null, load: () => Promise<Blob>) {
  const request = useMemo(() => ({ key }), [key]);
  const loader = useRef(load);
  useLayoutEffect(() => {
    loader.current = load;
  }, [load]);
  const [outcome, setOutcome] = useState<{ request: typeof request; url: string | null } | null>(null);

  useEffect(() => {
    if (request.key === null) return;
    let current = true;
    let made: string | null = null;
    void Promise.resolve().then(async () => {
      if (!current) return;
      try {
        const blob = await loader.current();
        if (!current) return;
        made = URL.createObjectURL(blob);
        setOutcome({ request, url: made });
      } catch {
        if (current) setOutcome({ request, url: null });
      }
    });
    return () => {
      current = false;
      if (made) URL.revokeObjectURL?.(made);
    };
  }, [request]);

  const result = outcome?.request === request ? outcome : null;
  return {
    url: result?.url ?? null,
    failed: result !== null && result.url === null,
    fail: () => {
      if (request.key !== null) setOutcome({ request, url: null });
    },
  };
}
