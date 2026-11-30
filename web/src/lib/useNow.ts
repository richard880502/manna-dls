import { useCallback, useEffect, useState } from "react";

export function useNow(active: boolean, ms = 1000) {
  const [now, setNow] = useState(() => Date.now());
  const refresh = useCallback(() => setNow(Date.now()), []);
  useEffect(() => {
    if (!active) return;
    const timer = setInterval(refresh, ms);
    return () => clearInterval(timer);
  }, [active, ms, refresh]);
  return [now, refresh] as const;
}
