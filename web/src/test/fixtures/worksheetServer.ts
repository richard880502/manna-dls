import { screen } from "@testing-library/react";
import { vi } from "vitest";
import type { SaveWorksheetRequest, WorksheetState } from "../../api/types";
import { baseRoutes, respond, type MockCall } from "../mockApi";
import { mockWorksheetApi as mockApi } from "./prep";

const WS = "/api/worksheets/5";

/** Leaves the page, which saves at once, and waits for the time of that save. */
export async function settleWorksheet() {
  window.dispatchEvent(new Event("blur"));
  await screen.findByText(/^已自動儲存 \d\d:\d\d/);
}

/**
 * A server that keeps what it is sent: a save is checked against the version it was edited from
 * (409 when another version came in between, like the real one) and a reload gets the latest.
 */
export function worksheetServer(initial: WorksheetState, routes: Parameters<typeof mockApi>[0] = {}) {
  let current = initial;
  const saves: SaveWorksheetRequest[] = [];
  const api = mockApi({
    ...baseRoutes(),
    "GET /api/worksheets": [],
    ...routes,
    [`GET ${WS}`]: () => current,
    [`PUT ${WS}`]: (call: MockCall) => {
      const body = call.body as SaveWorksheetRequest;
      saves.push(body);
      if (body.content && body.base_version_no !== current.version_no) {
        return respond(409, { error: { code: "conflict", message: "請重新載入" } });
      }
      const { base_version_no: _base, ...rest } = body;
      current = {
        ...current,
        ...(rest as Partial<WorksheetState>),
        content: body.content ?? current.content,
        version_no: body.content ? current.version_no + 1 : current.version_no,
        saved_at: "2026-11-18T09:30:00Z",
      };
      return current;
    },
  });
  return { api, saves, now: () => current };
}

/** Stored pictures answer a small JPEG, shown as `blob:img-<id>`. */
export function stubPictures() {
  const mocked = globalThis.fetch;
  const urls = new Map<Blob, string>();
  vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
    const id = /\/api\/worksheets\/\d+\/images\/(\d+)$/.exec(String(input))?.[1];
    if (id === undefined) return mocked(input, init);
    await mocked(input, init);
    const blob = new Blob(["jpeg"], { type: "image/jpeg" });
    urls.set(blob, `blob:img-${id}`);
    return { ok: true, status: 200, blob: async () => blob, headers: { get: () => null } } as unknown as Response;
  });
  vi.stubGlobal(
    "URL",
    Object.assign(URL, { createObjectURL: (b: Blob) => urls.get(b) ?? "blob:unknown", revokeObjectURL: vi.fn() }),
  );
}
