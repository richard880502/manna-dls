import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { Dashboard } from "../research/Dashboard";
import { placeSearch, readPlace } from "../research/dashboardModel";
import { mockApi, respond, signIn } from "../test/mockApi";
import { stubDownload } from "../test/download";

const API = "/api/research";
const DATE = "2026-12-18T00:00:00Z";
const ROUND = {
  id: 3,
  started_at: DATE,
  ended_at: null,
  models: [
    { id: 11, provider: "openai", model: "gpt-blind-a", weight: 0.5, stopped_at: null },
    { id: 12, provider: "anthropic", model: "claude-blind-b", weight: 0.5, stopped_at: "2026-12-20T00:00:00Z" },
  ],
};
const MODELS = [
  {
    model_id: 11, provider: "openai", model: "gpt-blind-a", weight: 0.5, stopped_at: null,
    teachers: 20, sessions: 25, results: 40, done: 36, failed_rate: 0.45, timeout_rate: 0.125,
    wait_median_secs: 12.34, wait_p95_secs: 45.6, tokens: 12345, ratings: 32, rated_teachers: 12,
    score_mean: 3.5, score_teacher_mean: 3.75, score_counts: [0, 1, 2, 9, 20], answer_rate: 0.8,
    reasons: { "內容有用": 10, "速度太快": 5 }, thumbs_up: 30, thumbs_down: 4, export_rate: 0.5,
    edits_per_result: 1.25, enough: true, mismatched: 0,
  },
  {
    model_id: 12, provider: "anthropic", model: "claude-blind-b", weight: 0.5, stopped_at: "2026-12-20T00:00:00Z",
    teachers: 5, sessions: 6, results: 8, done: 7, failed_rate: 0, timeout_rate: 0,
    wait_median_secs: 8.5, wait_p95_secs: 9, tokens: 1000, ratings: 4, rated_teachers: 3,
    score_mean: 2.5, score_teacher_mean: 2.5, score_counts: [1, 0, 1, 1, 1], answer_rate: null,
    reasons: { "內容有用": 3 }, thumbs_up: 1, thumbs_down: 0, export_rate: 0,
    edits_per_result: 0, enough: false, mismatched: 2,
  },
];

it("compares the blind round's models, filters them, shows comments and downloads the CSV", async () => {
  signIn();
  const { createObjectURL } = stubDownload("blob:blind");
  const calls = mockApi({
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: {
      teachers: 1, worksheets: 0, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {},
    },
    [`GET ${API}/teachers`]: { next_offset: null, items: [] },
    [`GET ${API}/blind/rounds`]: [ROUND],
    [`GET ${API}/blind/rounds/3`]: {
      round: ROUND, filters: { result_kind: null, school_track: null, include_staff: false },
      tracks: ["general", "special"], models: MODELS,
    },
    [`GET ${API}/blind/rounds/3/models/11/comments`]: [{
      turn_id: 101, research_id: "T-07", score: 5, reasons: ["內容有用"], comment: "很好用",
      worksheet_id: 8, rated_at: DATE,
    }],
    [`GET ${API}/blind/rounds/3/export`]: respond(200, "turn_id,session_id\n"),
  });
  const user = userEvent.setup();
  render(<Dashboard />);
  await user.click(await screen.findByRole("button", { name: "模型比較" }));
  const table = await screen.findByRole("table");
  expect(within(table).getByRole("button", { name: "gpt-blind-a" })).toBeInTheDocument();
  expect(within(table).getByRole("button", { name: "claude-blind-b" })).toBeInTheDocument();
  expect(within(table).getByText("45%")).toBeInTheDocument();
  expect(within(table).getByText("13%")).toBeInTheDocument();
  expect(within(table).getByText("12.3 秒／45.6 秒")).toBeInTheDocument();
  expect(within(table).getByText("12,345")).toBeInTheDocument();
  expect(within(table).getByText("3.50（32 筆、12 位老師）")).toBeInTheDocument();
  expect(within(table).getByText("3.75")).toBeInTheDocument();
  expect(within(table).getByText("0／1／2／9／20")).toBeInTheDocument();
  expect(within(table).getByText("80%")).toBeInTheDocument();
  expect(within(table).getByText("內容有用 10、速度太快 5")).toBeInTheDocument();
  expect(within(table).getByText("30／4")).toBeInTheDocument();
  expect(within(table).getByText("50%")).toBeInTheDocument();
  expect(within(table).getByText("1.25")).toBeInTheDocument();
  expect(within(table).getByText("資料還不夠比較")).toBeInTheDocument();
  expect(within(table).getByText("有 2 筆結果實際使用的模型和分配的不同")).toBeInTheDocument();
  expect(within(table).getAllByText("—")).toHaveLength(1);
  await user.selectOptions(screen.getByLabelText("結果種類"), "worksheet");
  await waitFor(() => {
    const compared = calls.callsTo("GET", `${API}/blind/rounds/3`);
    expect(compared.some((call) => call.url.includes("result_kind=worksheet"))).toBe(true);
  });
  await user.click(await screen.findByRole("button", { name: "gpt-blind-a" }));
  expect(await screen.findByText("很好用")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "學習單紀錄" })).toBeInTheDocument();
  await user.click(screen.getByRole("checkbox", { name: /包含老師留言/ }));
  await user.click(screen.getByRole("button", { name: "下載 CSV" }));
  const exported = calls.callsTo("GET", `${API}/blind/rounds/3/export`);
  expect(exported.some((call) => call.url.includes("comments=true"))).toBe(true);
  expect(createObjectURL).toHaveBeenCalledTimes(1);
});

it.each([
  [{ not_exported: 1234 }, "CSV 不含 1,234 筆：老師沒有同意研究使用，或還沒有回答。"],
  [{ not_exported: 0 }, null],
  [{}, null],
])("says how many rows the CSV leaves out: %j", async (extra, note) => {
  signIn();
  window.history.replaceState(null, "", "/dashboard?view=models");
  mockApi({
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: {
      teachers: 1, worksheets: 0, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {},
    },
    [`GET ${API}/teachers`]: { next_offset: null, items: [] },
    [`GET ${API}/blind/rounds`]: [ROUND],
    [`GET ${API}/blind/rounds/3`]: {
      round: ROUND, filters: { result_kind: null, school_track: null, include_staff: false },
      tracks: ["general"], models: MODELS, ...extra,
    },
  });
  render(<Dashboard />);
  const controls = (await screen.findByRole("button", { name: "下載 CSV" })).parentElement!;
  if (note) expect(within(controls).getByText(note)).toBeInTheDocument();
  else expect(screen.queryByText(/CSV 不含/)).not.toBeInTheDocument();
});

it("reads the models view from the address", () => {
  expect(readPlace("?view=models").view).toBe("models");
  expect(placeSearch({ teacher: null, worksheet: null, view: "models", section: "worksheets" })).toBe("?view=models");
});
