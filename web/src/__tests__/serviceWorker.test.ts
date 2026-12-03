// sw.js run against a stand-in browser, and the list of files the build gives it.
import { afterEach, describe, expect, it, vi } from "vitest";
import source from "../pwa/sw.js?raw";
import { missingShellFiles, PUBLIC_SHELL, shellFiles } from "../pwa/vitePlugin";

const ORIGIN = "https://app.test";

interface Answer {
  status: number;
  ok: boolean;
  from: string;
  clone: () => Answer;
}

function answer(from: string, status = 200): Answer {
  const response: Answer = { status, ok: status >= 200 && status < 300, from, clone: () => response };
  return response;
}

const pathOf = (target: string | { url: string }) =>
  new URL(typeof target === "string" ? target : target.url, ORIGIN).pathname;

/** One build's worker in a browser whose caches are `stores`. */
function installWorker(
  network: (path: string) => Promise<Answer>,
  version = "new",
  stores = new Map<string, Map<string, Answer>>(),
) {
  const handlers: Record<string, (event: never) => void> = {};
  const store = (name: string) => {
    const found = stores.get(name) ?? new Map<string, Answer>();
    stores.set(name, found);
    return found;
  };
  const fetch = (request: { url: string }) => network(pathOf(request));
  const caches = {
    open: async (name: string) => ({
      addAll: async (requests: { url: string }[]) => {
        for (const request of requests) {
          const response = await fetch(request);
          if (!response.ok) throw new Error("addAll");
          store(name).set(pathOf(request), response);
        }
      },
      put: async (request: { url: string }, response: Answer) => void store(name).set(pathOf(request), response),
      keys: async () => [...store(name).keys()].map((url) => ({ url })),
      delete: async (request: { url: string }) => store(name).delete(pathOf(request)),
      match: async (target: string) => store(name).get(pathOf(target)),
    }),
    keys: async () => [...stores.keys()],
    delete: async (name: string) => stores.delete(name),
    match: async (target: string | { url: string }, options?: { cacheName: string }) => {
      const names = options ? [options.cacheName] : [...stores.keys()];
      return names.map((name) => stores.get(name)?.get(pathOf(target))).find(Boolean);
    },
  };
  const self = {
    __MANNA_SHELL__: { version, precache: ["/index.html", "/assets/main-1.js", "/manifest.webmanifest"] },
    location: { origin: ORIGIN },
    addEventListener: (type: string, handler: (event: never) => void) => {
      handlers[type] = handler;
    },
    skipWaiting: async () => undefined,
    clients: { claim: async () => undefined },
  };
  class FakeRequest {
    constructor(readonly url: string) {}
  }
  new Function("self", "caches", "fetch", "Request", source)(self, caches, fetch, FakeRequest);

  const lifecycle = async (type: "install" | "activate") => {
    let done: Promise<unknown> = Promise.resolve();
    handlers[type]?.({ waitUntil: (promise: Promise<unknown>) => (done = promise) } as never);
    await done;
  };
  /** What the worker answers with; undefined when it leaves the request to the browser. */
  const request = (path: string, mode = "cors", method = "GET") => {
    let response: Promise<Answer> | undefined;
    handlers.fetch?.({
      request: { url: `${ORIGIN}${path}`, method, mode },
      respondWith: (promise: Promise<Answer>) => (response = promise),
      waitUntil: () => undefined,
    } as never);
    return response;
  };
  return { stores, lifecycle, request };
}

/** A network that works until `down()`. */
function network() {
  let state: "up" | "down" | "silent" | "broken" = "up";
  return {
    set: (next: typeof state) => {
      state = next;
    },
    fetch: (path: string): Promise<Answer> => {
      if (state === "down") return Promise.reject(new TypeError("offline"));
      if (state === "silent") return new Promise(() => undefined);
      return Promise.resolve(answer(`network ${path}`, state === "broken" ? 502 : 200));
    },
  };
}

afterEach(() => vi.useRealTimers());

describe("service worker", () => {
  it("never answers for the API, the research dashboard or anything that writes", async () => {
    const worker = installWorker(network().fetch);
    await worker.lifecycle("install");

    expect(worker.request("/api/runs/9")).toBeUndefined();
    expect(worker.request("/api/me")).toBeUndefined();
    expect(worker.request("/dashboard", "navigate")).toBeUndefined();
    expect(worker.request("/runs/9", "navigate", "POST")).toBeUndefined();
    const saved = [...worker.stores.values()].flatMap((store) => [...store.keys()]);
    expect(saved.some((path) => path.startsWith("/api"))).toBe(false);
  });

  it("opens a page from the network, and from the saved shell when the network cannot", async () => {
    const net = network();
    const worker = installWorker(net.fetch);
    await worker.lifecycle("install");

    expect((await worker.request("/runs/9", "navigate"))?.from).toBe("network /runs/9");
    net.set("down");
    expect((await worker.request("/runs/9", "navigate"))?.from).toBe("network /index.html");
    expect((await worker.request("/assets/main-1.js"))?.from).toBe("network /assets/main-1.js");
    expect((await worker.request("/manifest.webmanifest"))?.from).toBe("network /manifest.webmanifest");
    net.set("broken");
    expect((await worker.request("/runs/9", "navigate"))?.from).toBe("network /index.html");
  });

  it("does not make a weak network wait", async () => {
    vi.useFakeTimers();
    const net = network();
    const worker = installWorker(net.fetch);
    await worker.lifecycle("install");
    net.set("silent");

    const opened = worker.request("/runs/9", "navigate");
    await vi.advanceTimersByTimeAsync(4000);
    expect((await opened)?.from).toBe("network /index.html");
  });

  it("keeps the shell of the build before for one more round", async () => {
    const net = network();
    const stores = new Map<string, Map<string, Answer>>();
    const deploy = async (version: string) => {
      const worker = installWorker(net.fetch, version, stores);
      await worker.lifecycle("install");
      await worker.lifecycle("activate");
      return worker;
    };
    const shells = () => [...stores.keys()].filter((name) => name.startsWith("manna-shell-")).sort();

    await deploy("a");
    await deploy("b");
    expect(shells()).toEqual(["manna-shell-a", "manna-shell-b"]);
    await deploy("c");
    expect(shells()).toEqual(["manna-shell-b", "manna-shell-c"]);

    // A build whose install failed never ran, so it is not "the one before".
    net.set("broken");
    await expect(installWorker(net.fetch, "d", stores).lifecycle("install")).rejects.toThrow();
    net.set("up");
    await deploy("e");
    expect(shells()).toEqual(["manna-shell-c", "manna-shell-e"]);
  });

  it("keeps a font once used", async () => {
    const net = network();
    const worker = installWorker(net.fetch);
    await worker.lifecycle("install");
    await worker.lifecycle("activate");

    await worker.request("/assets/font-7.woff2");
    await Promise.resolve();
    net.set("down");
    expect((await worker.request("/assets/font-7.woff2"))?.from).toBe("network /assets/font-7.woff2");
  });
});

describe("the saved shell of a build", () => {
  const chunk = (fileName: string, more: object = {}) => ({ type: "chunk" as const, fileName, ...more });
  const bundle = (html: string) => ({
    "index.html": { type: "asset" as const, fileName: "index.html", source: html },
    "assets/main-1.js": chunk("assets/main-1.js", {
      name: "main",
      isEntry: true,
      imports: ["assets/shared-2.js"],
      viteMetadata: { importedCss: new Set(["assets/main-3.css"]) },
    }),
    "assets/shared-2.js": chunk("assets/shared-2.js"),
    "assets/dashboard-4.js": chunk("assets/dashboard-4.js", { name: "dashboard", isEntry: true }),
    "assets/font-5.woff2": { type: "asset" as const, fileName: "assets/font-5.woff2" },
  });

  it("is the app's page, scripts, styles and icons: not the dashboard, not the fonts", () => {
    expect(shellFiles(bundle("<html>")).precache).toEqual([
      "/index.html",
      "/assets/main-1.js",
      "/assets/main-3.css",
      "/assets/shared-2.js",
      ...PUBLIC_SHELL,
    ]);
  });

  it("stops the build when a public file it saves is gone", async () => {
    const there = async () => undefined;
    expect(await missingShellFiles("/public", there)).toEqual([]);
    const gone = async (path: string) => {
      if (path === "/public/icon-192.png") throw new Error("ENOENT");
    };
    expect(await missingShellFiles("/public", gone)).toEqual(["/icon-192.png"]);
  });

  it("has a new version when the page changes", () => {
    expect(shellFiles(bundle("<html>")).version).toBe(shellFiles(bundle("<html>")).version);
    expect(shellFiles(bundle("<html lang>")).version).not.toBe(shellFiles(bundle("<html>")).version);
  });
});
