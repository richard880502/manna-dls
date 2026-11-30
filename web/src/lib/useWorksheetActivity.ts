import { useEffect } from "react";
import { api } from "../api/client";
export const WORKSHEET_ACTIVITY_RECORDED = "manna:worksheet-activity-recorded";
import { loadToken } from "./storage";

const IDLE_MS = 60_000;
const FLUSH_MS = 15_000;
const MAX_SEGMENT_MS = 30_000;
const INPUT_EVENTS = ["pointerdown", "keydown", "input", "wheel", "touchmove"] as const;

/** Count foreground use after an interaction, with a short idle cutoff. Never send content or page IDs. */
export function useWorksheetActivity(enabled = true) {
  useEffect(() => {
    if (!enabled) return;
    const token = loadToken();
    if (!token) return;

    let started: number | null = null;
    let activeUntil = 0;
    const record = (start: number, end: number) => {
      void api.recordWorksheetActivity(token, start, end)
        .then(() => window.dispatchEvent(new Event(WORKSHEET_ACTIVITY_RECORDED)))
        .catch(() => undefined);
    };

    function flush(now = Date.now()) {
      if (started === null) return;
      const end = Math.min(now, activeUntil);
      if (end > started) {
        const start = Math.max(started, end - MAX_SEGMENT_MS);
        record(start, end);
      }
      started = now < activeUntil ? now : null;
    }

    function onInput() {
      if (document.visibilityState !== "visible" || !document.hasFocus()) return;
      const now = Date.now();
      if (started === null || now >= activeUntil) {
        flush(now);
        started = now;
      }
      activeUntil = now + IDLE_MS;
    }

    function stop() {
      flush();
      started = null;
      activeUntil = 0;
    }

    function onVisibility() {
      if (document.visibilityState !== "visible") stop();
    }

    for (const event of INPUT_EVENTS) document.addEventListener(event, onInput, { capture: true, passive: true });
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("blur", stop);
    window.addEventListener("pagehide", stop);
    const timer = window.setInterval(() => flush(), FLUSH_MS);
    return () => {
      window.clearInterval(timer);
      for (const event of INPUT_EVENTS) document.removeEventListener(event, onInput, true);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("blur", stop);
      window.removeEventListener("pagehide", stop);
      stop();
    };
  }, [enabled]);
}
