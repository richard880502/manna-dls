import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { Dashboard } from "../research/Dashboard";
import { mockApi, respond, signIn } from "../test/mockApi";

const API = "/api/research";
const DATE = "2026-11-29T00:00:00Z";
const SAMPLE = "<img src=x onerror=alert(1)>";

it("allows a PI to browse history, marks estimates and shows model messages as plain text", async () => {
  signIn();
  mockApi({
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: { teachers: 1, worksheets: 1, model_calls: 3, estimated_calls: 1, adopted: 2, reviewed: 4, entries: { prep: 1 } },
    [`GET ${API}/teachers`]: { next_offset: null, items: [{ id: 7, research_id: "T-07", school_track: "general", worksheet_count: 1 }] },
    [`GET ${API}/teachers/7`]: { id: 7, research_id: "T-07", school_track: "general", worksheet_count: 1 },
    [`GET ${API}/teachers/7/worksheets`]: { next_offset: null, items: [{
      id: 8, title: "Sample worksheet", entry: "prep", prep_entry: "home", has_template: true,
      created_at: DATE, deleted_at: null, version_count: 2, model_count: 3, estimated_model_count: 1,
    }] },
    [`GET ${API}/worksheets/8`]: {
      id: 8, teacher_id: 7, teacher_research_id: "T-07", title: "Sample worksheet", entry: "prep",
      prep_entry: "home", has_template: true, created_at: DATE, deleted_at: null, version_count: 2,
      model_count: 3, estimated_model_count: 1,
    },
    [`GET ${API}/worksheets/8/timeline`]: { next_offset: null, items: [{
      kind: "model", event_id: 44, created_at: DATE, label: "worksheet_tasks", estimated: true,
    }] },
    [`GET ${API}/worksheets/8/events/model/44`]: {
      kind: "model", event_id: 44, created_at: DATE, label: "worksheet_tasks", estimated: true,
      details: { model: "fake-model", status: "shown", prompt: { system: "System text", user: SAMPLE }, output: { text: SAMPLE } },
    },
  });
  const { container } = render(<Dashboard />);
  const user = userEvent.setup();
  expect(await screen.findByText("50%")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /T-07/ }));
  const sheet = await screen.findByRole("button", { name: "Sample worksheet" });
  expect(sheet.closest("tr")).toHaveTextContent("有範本");
  await user.click(sheet);
  const timeline = await screen.findByRole("button", { name: /AI 呼叫.*推估/ });
  await user.click(timeline);
  expect(await screen.findByText(SAMPLE, { exact: true })).toBeInTheDocument();
  expect(screen.getByText("System text")).toBeInTheDocument();
  expect(container.querySelector("img")).toBeNull();
  expect(within(screen.getByRole("main")).getByText("下載歷程")).toBeInTheDocument();
});

it("denies access without loading research results for a regular teacher", async () => {
  signIn();
  const calls = mockApi({ [`GET ${API}/session`]: respond(403, { error: { message: "僅主持人可使用。" } }) });
  render(<Dashboard />);
  expect(await screen.findByRole("alert")).toHaveTextContent("此頁僅限主持人查閱");
  expect(calls.callsTo("GET", `${API}/teachers`)).toHaveLength(0);
  expect(calls.callsTo("GET", `${API}/overview`)).toHaveLength(0);
});

it("signs in with the site's Google sign-in and comes back to the dashboard", async () => {
  mockApi({ "GET /api/auth/config": { google: true, registration_open: true } });
  render(<Dashboard />);
  const button = await screen.findByRole("link", { name: "使用 Google 帳戶繼續" });
  expect(button).toHaveAttribute("href", "/api/auth/google/start?next=%2Fdashboard");
  expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
});

it("says sign-in is unavailable when the server has no Google sign-in", async () => {
  mockApi({});
  render(<Dashboard />);
  expect(await screen.findByRole("alert")).toHaveTextContent("目前無法登入");
  expect(screen.queryByRole("link", { name: "使用 Google 帳戶繼續" })).not.toBeInTheDocument();
  expect(document.querySelector("input")).toBeNull();
});

it("downloads a teacher's CoRe records", async () => {
  signIn();
  // jsdom has no object URLs, so the file save is stubbed out and put back afterwards.
  const createObjectURL = vi.fn(() => "blob:core");
  const revokeObjectURL = vi.fn();
  const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
  const originalCreate = URL.createObjectURL;
  const originalRevoke = URL.revokeObjectURL;
  URL.createObjectURL = createObjectURL;
  URL.revokeObjectURL = revokeObjectURL;
  try {
    const calls = mockApi({
      [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
      [`GET ${API}/overview`]: {
        teachers: 1, worksheets: 0, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {},
      },
      [`GET ${API}/teachers`]: {
        next_offset: null,
        items: [{ id: 7, research_id: "T-07", school_track: "general", worksheet_count: 0 }],
      },
      [`GET ${API}/teachers/7`]: { id: 7, research_id: "T-07", school_track: "general", worksheet_count: 0 },
      [`GET ${API}/teachers/7/worksheets`]: { next_offset: null, items: [] },
      [`GET ${API}/teachers/7/core-assists`]: { next_offset: null, items: [] },
      [`GET ${API}/teachers/7/core-export`]: respond(200, "teacher_research_id\n", {
        "x-next-offset": "200",
        "x-content-sha256": "abc123",
      }),
    });
    const user = userEvent.setup();
    render(<Dashboard />);
    await user.click(await screen.findByRole("button", { name: /T-07/ }));
    await user.click(await screen.findByRole("button", { name: "單元 CoRe 協助" }));
    await user.click(screen.getByText("下載 CoRe 紀錄"));
    expect(screen.getByText(/每一題的答案版本與時間/)).toBeInTheDocument();
    expect(screen.queryByText("XLSX")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "從頭下載" }));
    expect(await screen.findByRole("button", { name: "下載下一批" })).toBeInTheDocument();
    expect(screen.getByText(/第 1 筆起/)).toBeInTheDocument();
    expect(screen.getByText("abc123")).toBeInTheDocument();
    const exported = calls.callsTo("GET", `${API}/teachers/7/core-export`);
    expect(exported).toHaveLength(1);
    expect(exported[0]?.url).toContain("format=csv&offset=0&limit=200");
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(click).toHaveBeenCalledTimes(1);
  } finally {
    URL.createObjectURL = originalCreate;
    URL.revokeObjectURL = originalRevoke;
    click.mockRestore();
  }
});
