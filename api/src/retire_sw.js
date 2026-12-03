// Served at /sw.js by a build that has no service worker of its own (the installed app's offline
// support was taken out): it takes the place of the one browsers still have, deletes what that
// saved and goes away. A 404 would leave the old one running (docs/API.md「安裝成 app 與離線」).
self.addEventListener("install", () => self.skipWaiting());

self.addEventListener("activate", (event) => event.waitUntil(retire()));

async function retire() {
  for (const name of await caches.keys()) {
    if (name.startsWith("manna-")) await caches.delete(name);
  }
  // Only pages the old worker was serving are listed, so a page that registers this one again is
  // not reloaded over and over.
  const pages = await self.clients.matchAll({ type: "window" });
  await self.registration.unregister();
  // Not awaited: a navigation cannot finish while this worker is still activating.
  for (const page of pages) page.navigate(page.url).catch(() => undefined);
}
