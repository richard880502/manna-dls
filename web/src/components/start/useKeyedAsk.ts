import { useCallback, useEffect, useRef, useState } from "react";

/**
 * A question to Manna about what `key` names now. It lives in the guided start, not in a card, so an
 * answer that arrives while another card is open is still kept; an answer about something since
 * changed is neither kept nor waited for.
 */
export function useKeyedAsk(key: string) {
  const [asking, setAsking] = useState<string | null>(null);
  const latest = useRef(0);
  const inFlight = useRef<string | null>(null);
  const attached = useRef(key);
  useEffect(() => {
    attached.current = key;
  }, [key]);
  /** `work` answers also when it fails (it does not throw). */
  const run = useCallback(async <T,>(work: () => Promise<T>, keep: (answer: T) => void) => {
    const request = ++latest.current;
    const asked = attached.current;
    inFlight.current = asked;
    setAsking(asked);
    const answer = await work();
    // A later request is left to answer for itself.
    if (request !== latest.current) return;
    inFlight.current = null;
    setAsking(null);
    if (attached.current === asked) keep(answer);
  }, []);
  /** Whether this question is out already. */
  const waitingFor = useCallback((asked: string) => inFlight.current === asked, []);
  /** Forget what is out: its answer is not kept. */
  const drop = useCallback(() => {
    latest.current++;
    inFlight.current = null;
    setAsking(null);
  }, []);
  return { loading: asking === key, run, waitingFor, drop };
}
