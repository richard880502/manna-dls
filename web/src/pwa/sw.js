// The service worker behind the installed app (docs/API.md「安裝成 app 與離線」, issue #254), so
// that /runs/:id opens without a network. The build puts
// `self.__MANNA_SHELL__ = { version, precache }` above this file (vitePlugin.ts).
//
// - Pages: the network first; the shell saved with this build when the network fails, answers
//   with a server error or is too slow (a weak classroom network).
// - /assets/* (content-hashed names): the saved copy first.
// - The manifest and icons: the network first, the saved copy as a fallback.
// - /api/* and the research dashboard's pages are never touched (its scripts and styles are
//   ordinary /assets/ files), so no teacher or research data is cached here.

const { version, precache } = self.__MANNA_SHELL__;
const SHELL = `manna-shell-${version}`;
const ASSETS = "manna-assets";
const STATE = "manna-state";
const ASSET_LIMIT = 300;
const PAGE_WAIT_MS = 4000;

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(SHELL)
      // "reload": from the server, never an older copy in the browser's HTTP cache. All or
      // nothing, so a saved index.html always has its own scripts beside it.
      .then((cache) => cache.addAll(precache.map((url) => new Request(url, { cache: "reload" }))))
      // The app is one bundle, already loaded by any open page, so a new build can take over now.
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(cleanUp().then(() => self.clients.claim()));
});

async function cleanUp() {
  // The shell of the worker before this one stays one more round: a page opened from it may
  // still ask for its files.
  const state = await caches.open(STATE);
  const previous = await (await state.match("/active-shell"))?.text();
  for (const name of await caches.keys()) {
    if (name.startsWith("manna-shell-") && name !== SHELL && name !== previous) await caches.delete(name);
  }
  await state.put("/active-shell", new Response(SHELL));
  // Fonts are saved as pages need them; the oldest go once there are too many.
  const assets = await caches.open(ASSETS);
  const saved = await assets.keys();
  for (const request of saved.slice(0, Math.max(0, saved.length - ASSET_LIMIT))) await assets.delete(request);
}

self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET") return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  const path = url.pathname;
  if (path === "/api" || path.startsWith("/api/") || path.startsWith("/dashboard")) return;
  if (request.mode === "navigate") event.respondWith(page(request));
  else if (path.startsWith("/assets/")) event.respondWith(asset(event));
  else if (precache.includes(path)) event.respondWith(shellFile(request, path));
});

/** Never stored from here: the saved index.html only changes together with its scripts (install). */
async function page(request) {
  const network = fetch(request);
  const saved = await caches.match("/index.html", { cacheName: SHELL });
  if (!saved) return network;
  let timer;
  const tooSlow = new Promise((resolve) => {
    timer = setTimeout(() => resolve(saved), PAGE_WAIT_MS);
  });
  const answered = network.then(
    (response) => (response.status >= 500 ? saved : response),
    () => saved,
  );
  return Promise.race([answered, tooSlow]).finally(() => clearTimeout(timer));
}

async function asset(event) {
  const saved = await caches.match(event.request);
  if (saved) return saved;
  const response = await fetch(event.request);
  if (response.status === 200) {
    const copy = response.clone();
    event.waitUntil(
      caches
        .open(ASSETS)
        .then((cache) => cache.put(event.request, copy))
        .catch(() => undefined),
    );
  }
  return response;
}

async function shellFile(request, path) {
  const saved = () => caches.match(path, { cacheName: SHELL });
  try {
    const response = await fetch(request);
    return response.ok ? response : ((await saved()) ?? response);
  } catch (error) {
    const copy = await saved();
    if (copy) return copy;
    throw error;
  }
}
