// The installed app (issue #254): closed offline and reopened, the lesson in progress and every
// tap are still there; plus the 加入主畫面 line.
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { RecordOp, RunDetail } from "../api/types";
import { offlineConfig } from "../lib/offline";
import { createOp, editOp, loadQueue, RecordSync, saveQueue, uploadStoredOps } from "../lib/recordQueue";
import { listRunSnapshots, loadRunSnapshot, saveRunSnapshot } from "../lib/runSnapshot";
import { loadTeacher, QUEUE_PREFIX, RUN_SNAPSHOT_PREFIX, saveTeacher, storedKeys, TOKEN_STORAGE_KEY } from "../lib/storage";
import { installPlatform, watchInstallPrompt } from "../pwa/install";
import { fakeRecordServer, recordEvent } from "../test/fakeRecordServer";
import { baseRoutes, mockApi, renderApp, respond, signIn, teacher, type MockCall } from "../test/mockApi";

const SYNC = "/api/runs/9/events/sync";
const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148";
const ANDROID = "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 Chrome/140.0 Mobile Safari/537.36";

const runDetail = (overrides: Partial<RunDetail> = {}): RunDetail => ({
  id: 9,
  lesson_id: 7,
  lesson_title: "第 1 課：Not only… but also",
  unit_id: 1,
  unit_title: "倒裝句單元",
  started_at: "2026-11-12T01:00:00Z",
  ended_at: null,
  review_completed_at: null,
  good_count: 0,
  stuck_count: 0,
  class_id: null,
  class_name: null,
  events: [],
  plan: null,
  remotes: [],
  ...overrides,
});

/** The classroom with no network: every request fails. */
function goOffline() {
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => {
      throw new TypeError("Failed to fetch");
    }),
  );
}

/** What the installed app left on the device when it was closed during a lesson. */
function leftOnDevice(ops: RecordOp[] = [createOp("good", "tablet")]) {
  signIn();
  saveTeacher(teacher);
  saveRunSnapshot(runDetail({ events: [recordEvent("seen-before", "2026-11-12T01:05:00Z")] }));
  saveQueue("run:9", ops);
}

function serverRoutes(detail: RunDetail = runDetail()) {
  const server = fakeRecordServer();
  server.events.set("seen-before", recordEvent("seen-before", "2026-11-12T01:05:00Z"));
  const routes = {
    ...baseRoutes(),
    "GET /api/runs/9": () => ({ ...detail, events: [...server.events.values()] }),
    [`POST ${SYNC}`]: (call: MockCall) => server.apply((call.body as { ops: RecordOp[] }).ops),
  };
  return { server, routes };
}

describe("reopening the installed app offline", () => {
  it("opens the lesson in progress with its bookmarks, keeps new taps and uploads once on reconnect", async () => {
    leftOnDevice();
    goOffline();
    const user = userEvent.setup();
    renderApp("/runs/9");

    expect(await screen.findByRole("heading", { name: "第 1 課：Not only… but also" })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "這節課記了 2 次" })).toBeInTheDocument();
    expect(await screen.findByText(/^目前連不上伺服器/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "有問題" }));
    expect(loadQueue("run:9").map((op) => op.kind)).toEqual(["create", "create"]);

    const { server, routes } = serverRoutes();
    mockApi(routes);
    act(() => {
      window.dispatchEvent(new Event("online"));
    });
    expect(await screen.findByText("全部已同步")).toBeInTheDocument();
    expect(server.events.size).toBe(3);
    expect(loadQueue("run:9")).toEqual([]);
    await waitFor(() => expect(loadRunSnapshot(9)?.events).toHaveLength(3));
  });

  it("starts at the home page, so it offers the way back into class", async () => {
    leftOnDevice();
    goOffline();
    const user = userEvent.setup();
    renderApp("/");

    await user.click(await screen.findByRole("link", { name: "回到課堂" }));
    expect(await screen.findByRole("button", { name: "有好事" })).toBeInTheDocument();
  });

  it("does not wait on a server that never answers", async () => {
    offlineConfig.waitMs = 20;
    leftOnDevice();
    vi.stubGlobal("fetch", vi.fn(() => new Promise<Response>(() => undefined)));
    renderApp("/runs/9");

    expect(await screen.findByRole("button", { name: "有好事" })).toBeInTheDocument();
  });

  it("a session the server refuses still signs out; the copies go, the unsent bookmarks stay", async () => {
    leftOnDevice();
    mockApi({
      ...baseRoutes(),
      "GET /api/me": respond(401, { error: { code: "unauthorized", message: "請重新登入" } }),
    });
    renderApp("/runs/9");

    expect(await screen.findByText("登入已過期，請重新登入。")).toBeInTheDocument();
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBeNull();
    expect(loadTeacher()).toBeNull();
    expect(loadRunSnapshot(9)).toBeNull();
    expect(loadQueue("run:9")).toHaveLength(1);
  });

  it("forgets a lesson once it has ended", async () => {
    signIn();
    const { routes } = serverRoutes();
    mockApi({ ...routes, "POST /api/runs/9/end": { ...runDetail(), ended_at: "2026-11-12T02:00:00Z" } });
    const user = userEvent.setup();
    renderApp("/runs/9");

    await screen.findByRole("button", { name: "有好事" });
    await waitFor(() => expect(loadRunSnapshot(9)?.events).toHaveLength(1));
    expect(loadTeacher()?.id).toBe(teacher.id);
    await user.click(screen.getByRole("button", { name: "下課" }));
    await user.click(screen.getByRole("button", { name: "確定結束並回顧" }));
    await waitFor(() => expect(loadRunSnapshot(9)).toBeNull());
  });
});

describe("bookmarks left behind", () => {
  it("upload from any page; a refused one stays for the run's own page to explain", async () => {
    signIn();
    const refused = editOp("never-created", { note: "x" });
    saveQueue("run:9", [createOp("good", "phone"), refused]);
    const { server, routes } = serverRoutes();
    mockApi(routes);
    renderApp("/classes");

    await waitFor(() => expect(loadQueue("run:9")).toEqual([refused]));
    expect(server.events.size).toBe(2);
  });

  it("what the server refused is not asked again while the app is open", async () => {
    signIn();
    saveQueue("run:9", [editOp("never-created", { note: "x" })]);
    saveQueue("run:12", [createOp("good", "phone")]);
    const { routes } = serverRoutes();
    const api = mockApi({
      ...routes,
      "POST /api/runs/12/events/sync": respond(404, { error: { code: "not_found", message: "找不到這節課" } }),
    });
    renderApp("/classes");
    await waitFor(() => expect(api.callsTo("POST", SYNC)).toHaveLength(1));
    await waitFor(() => expect(api.callsTo("POST", "/api/runs/12/events/sync")).toHaveLength(1));

    for (let i = 0; i < 2; i++) {
      await act(async () => {
        window.dispatchEvent(new Event("online"));
        await new Promise((resolve) => setTimeout(resolve, 20));
      });
    }
    expect(api.callsTo("POST", SYNC)).toHaveLength(1);
    expect(api.callsTo("POST", "/api/runs/12/events/sync")).toHaveLength(1);
    expect(loadQueue("run:12")).toHaveLength(1);
  });

  it("a tap made while they are being sent is not lost", async () => {
    const first = createOp("good", "phone");
    const meanwhile = createOp("stuck", "phone");
    const server = fakeRecordServer();
    let calls = 0;
    saveQueue("run:9", [first]);

    await uploadStoredOps("run:9", async (ops) => {
      calls += 1;
      if (calls === 1) saveQueue("run:9", [...loadQueue("run:9"), meanwhile]);
      return server.apply(ops);
    });

    expect(server.events.size).toBe(2);
    expect(loadQueue("run:9")).toEqual([]);
  });

  it("the device's copy never replaces an answer from the server", () => {
    const sync = new RecordSync("run:9");
    expect(sync.confirmed()).toBeNull();
    sync.setSavedEvents([recordEvent("old", "2026-11-12T01:00:00Z")], null);
    expect(sync.getSnapshot().events).toHaveLength(1);
    expect(sync.confirmed()).toBeNull();
    sync.setServerEvents([], null);
    sync.setSavedEvents([recordEvent("old", "2026-11-12T01:00:00Z")], null);
    expect(sync.getSnapshot().events).toHaveLength(0);
    expect(sync.confirmed()).toEqual({ events: [], ended_at: null });
  });
});

describe("room for the unsent bookmarks", () => {
  it("keeps copies of the last two lessons only", () => {
    let now = Date.parse("2026-11-12T01:00:00Z");
    vi.spyOn(Date, "now").mockImplementation(() => (now += 1000));
    for (const id of [1, 2, 3]) saveRunSnapshot(runDetail({ id }));
    expect(storedKeys(RUN_SNAPSHOT_PREFIX).sort()).toEqual([`${RUN_SNAPSHOT_PREFIX}2`, `${RUN_SNAPSHOT_PREFIX}3`]);
    saveRunSnapshot(runDetail({ id: 2 }));
    saveRunSnapshot(runDetail({ id: 4 }));
    expect(listRunSnapshots().map((run) => run.id).sort()).toEqual([2, 4]);
  });

  it("gives up those copies when storage is too full for a bookmark", () => {
    saveRunSnapshot(runDetail());
    const setItem = Storage.prototype.setItem;
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(function (this: Storage, key: string, value: string) {
      if (key.startsWith(QUEUE_PREFIX) && storedKeys(RUN_SNAPSHOT_PREFIX).length > 0) {
        throw new DOMException("full", "QuotaExceededError");
      }
      setItem.call(this, key, value);
    });
    const tap = createOp("stuck", "phone");
    saveQueue("run:9", [tap]);
    // On the device itself, not only in memory: it survives the app being closed.
    expect(JSON.parse(window.localStorage.getItem(`${QUEUE_PREFIX}run:9`) ?? "[]")).toEqual([tap]);
    expect(storedKeys(RUN_SNAPSHOT_PREFIX)).toEqual([]);
  });
});

describe("加入主畫面", () => {
  it("knows which devices can add it", () => {
    expect(installPlatform(IPHONE, 5)).toBe("ios");
    expect(installPlatform("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 5)).toBe("ios");
    expect(installPlatform("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 0)).toBeNull();
    expect(installPlatform(ANDROID, 5)).toBe("android");
  });

  async function openOn(userAgent: string) {
    vi.spyOn(window.navigator, "userAgent", "get").mockReturnValue(userAgent);
    signIn();
    mockApi(serverRoutes().routes);
    const rendered = renderApp("/runs/9");
    await screen.findByRole("button", { name: "有好事" });
    return rendered;
  }

  it("tells an iPhone where the menu item is, until the teacher turns it off", async () => {
    const user = userEvent.setup();
    const first = await openOn(IPHONE);
    expect(screen.getByText(/按「分享」→「加入主畫面」/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "不用提示" }));
    expect(screen.queryByText(/加入主畫面」/)).not.toBeInTheDocument();
    first.unmount();
    await openOn(IPHONE);
    expect(screen.queryByRole("button", { name: "不用提示" })).not.toBeInTheDocument();
  });

  it("says nothing in the installed app", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: query === "(display-mode: standalone)",
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
    await openOn(IPHONE);
    expect(screen.queryByRole("button", { name: "不用提示" })).not.toBeInTheDocument();
  });

  it("offers Android's own install prompt when Chrome gives one", async () => {
    const user = userEvent.setup();
    await openOn(ANDROID);
    expect(screen.getByText(/Chrome 右上角/)).toBeInTheDocument();

    watchInstallPrompt();
    const prompt = vi.fn(async () => undefined);
    const event = Object.assign(new Event("beforeinstallprompt", { cancelable: true }), { prompt });
    act(() => {
      window.dispatchEvent(event);
    });
    expect(event.defaultPrevented).toBe(true);
    await user.click(screen.getByRole("button", { name: "加到主畫面" }));
    expect(prompt).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: "加到主畫面" })).not.toBeInTheDocument();
  });
});
