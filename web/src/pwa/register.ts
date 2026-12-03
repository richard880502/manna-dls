/**
 * Installs the service worker of the built app (sw.js). The dev server has no built files to
 * save, so it stays out of development.
 */
export function registerServiceWorker(enabled: boolean = import.meta.env.PROD): void {
  if (!enabled || !("serviceWorker" in navigator)) return;
  window.addEventListener("load", () => {
    navigator.serviceWorker
      .register("/sw.js", { updateViaCache: "none" })
      .then((registration) => {
        // An installed app can stay open for days without loading a page: look for a new build
        // each time the teacher comes back to it. The next launch then runs it.
        document.addEventListener("visibilitychange", () => {
          if (document.visibilityState === "visible") void registration.update().catch(() => undefined);
        });
      })
      .catch(() => undefined);
  });
}
