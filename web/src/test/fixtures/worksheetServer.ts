import type { SaveWorksheetRequest, WorksheetState } from "../../api/types";
import { baseRoutes, respond, type MockCall } from "../mockApi";
import { mockWorksheetApi as mockApi } from "./prep";

const WS = "/api/worksheets/5";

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
    ...routes,
  });
  return { api, saves, now: () => current };
}
