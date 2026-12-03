// 加到主畫面: Android Chrome offers an install prompt we can open later; iOS and iPadOS have
// none, so the app can only say where the menu item is.

import { useSyncExternalStore } from "react";

interface InstallPromptEvent extends Event {
  prompt: () => Promise<unknown>;
}

let offered: InstallPromptEvent | null = null;
const listeners = new Set<() => void>();

function offer(event: InstallPromptEvent | null): void {
  offered = event;
  listeners.forEach((listener) => listener());
}

/** The phone or tablet systems that can put the app on the home screen; null elsewhere. */
export function installPlatform(
  userAgent: string = navigator.userAgent,
  maxTouchPoints: number = navigator.maxTouchPoints ?? 0,
): "ios" | "android" | null {
  // iPadOS reports a Mac with a touch screen.
  if (/iPad|iPhone|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1)) return "ios";
  return /Android/.test(userAgent) ? "android" : null;
}

/** Running from the home screen, not in a browser tab. */
export function isStandalone(): boolean {
  return (
    window.matchMedia?.("(display-mode: standalone)").matches === true ||
    (navigator as Navigator & { standalone?: boolean }).standalone === true
  );
}

/** Chrome fires its install event early, so it is listened for before the app renders. */
export function watchInstallPrompt(): void {
  window.addEventListener("beforeinstallprompt", (event) => {
    if (!installPlatform()) return;
    event.preventDefault();
    offer(event as InstallPromptEvent);
  });
  window.addEventListener("appinstalled", () => offer(null));
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

/** The browser's install prompt, when it has offered one (usable once). */
export function useInstallPrompt(): (() => Promise<void>) | null {
  const event = useSyncExternalStore(subscribe, () => offered);
  if (!event) return null;
  return async () => {
    offer(null);
    await event.prompt();
  };
}
