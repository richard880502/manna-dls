import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { Dashboard } from "../research/Dashboard";
import { mockApi, queryOf, respond, signIn, type MockCall } from "../test/mockApi";

const API = "/api/research";
const SESSION = { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() };
const OVERVIEW = { teachers: 1, worksheets: 1, model_calls: 3, estimated_calls: 1, adopted: 2, reviewed: 4, entries: { prep: 1 } };
const T7 = { id: 7, research_id: "T-2026-007", school_track: "general", worksheet_count: 3,
  teaching_start_year: 104, teaching_break_years: 1, experience_years: 11, exp_talis: "6+", exp_vitae: "8-15", exp_10yr: "10 年以上" };
const T9 = { id: 9, research_id: "X-9", school_track: "vocational", worksheet_count: 0 };
const sheet = (id: number, title: string, created_at: string, version_count: number, model_count: number, estimated_model_count = 0) => ({
  id, title, entry: "prep", prep_entry: "home", has_template: id === 1, created_at, deleted_at: id === 3 ? created_at : null,
  version_count, model_count, estimated_model_count });
const SHEETS = [
  sheet(1, "Water cycle", "2026-10-01T01:00:00Z", 3, 2),
  sheet(2, "apple pie", "2026-10-03T01:00:00Z", 1, 5, 1),
  sheet(3, "Rain", "2026-10-02T01:00:00Z", 4, 0),
];
const RECORD = { ...sheet(1, "Water cycle", "2026-10-01T01:00:00Z", 3, 2, 1), teacher_id: 7, teacher_research_id: "T-2026-007" };
const ENTRIES = [
  { kind: "operation", event_id: 1, created_at: "2026-10-01T01:00:00Z", label: "worksheet_created", estimated: false },
  { kind: "model", event_id: 2, created_at: "2026-10-01T01:07:00Z", label: "worksheet_tasks", estimated: true },
  { kind: "version", event_id: 3, created_at: "2026-10-01T01:20:00Z", label: "generate", estimated: false },
  { kind: "model", event_id: 4, created_at: "2026-10-02T02:00:00Z", label: "worksheet_tasks", estimated: false },
];

function routes(extra: Parameters<typeof mockApi>[0] = {}) {
  return mockApi({
    [`GET ${API}/session`]: SESSION,
    [`GET ${API}/overview`]: OVERVIEW,
    [`GET ${API}/teachers`]: { next_offset: null, items: [T7, T9] },
    [`GET ${API}/teachers/7`]: T7,
    [`GET ${API}/teachers/9`]: T9,
    [`GET ${API}/teachers/7/worksheets`]: { next_offset: null, items: SHEETS },
    [`GET ${API}/worksheets/1`]: RECORD,
    [`GET ${API}/worksheets/1/timeline`]: { next_offset: null, items: ENTRIES },
    [`GET ${API}/worksheets/1/events/model/2`]: { ...ENTRIES[1], details: { model: "fake-model", status: "shown",
      prompt: { system: "System text", user: "User text" }, output: { text: "Answer" } } },
    [`GET ${API}/graph`]: respond(503, { error: { message: "圖譜暫停" } }),
    ...extra,
  });
}

const textOf = (node: Element | undefined): string => node?.textContent ?? "";

it("keeps the place in the address and steps back one level", async () => {
  signIn();
  routes();
  const user = userEvent.setup();
  render(<Dashboard />);
  await screen.findByText("50%");
  const start = window.history.length;
  await user.click(screen.getByRole("button", { name: /T-2026-007/ }));
  expect(await screen.findByRole("heading", { level: 1, name: "T-2026-007" })).toBeInTheDocument();
  expect(window.location.search).toBe("?teacher=7");
  await user.click(screen.getByRole("button", { name: "Water cycle" }));
  expect(await screen.findByRole("heading", { level: 1, name: "Water cycle" })).toBeInTheDocument();
  expect(window.location.search).toBe("?teacher=7&worksheet=1");
  expect(window.history.length).toBe(start + 2);
  const crumbs = screen.getByRole("navigation", { name: "所在位置" });
  expect(within(crumbs).getByRole("button", { name: "T-2026-007" })).toBeInTheDocument();
  expect(within(crumbs).getByText("Water cycle")).toBeInTheDocument();
  act(() => {
    window.history.replaceState(null, "", "/?teacher=7");
    window.dispatchEvent(new PopStateEvent("popstate"));
  });
  expect(await screen.findByRole("heading", { level: 1, name: "T-2026-007" })).toBeInTheDocument();
  expect(await screen.findByRole("button", { name: "Water cycle" })).toBeInTheDocument();
});

it("opens the place an address names", async () => {
  signIn();
  const calls = routes();
  window.history.replaceState(null, "", "/dashboard?teacher=7&worksheet=1");
  const user = userEvent.setup();
  render(<Dashboard />);
  expect(await screen.findByRole("heading", { level: 1, name: "Water cycle" })).toBeInTheDocument();
  const crumbs = screen.getByRole("navigation", { name: "所在位置" });
  const crumb = within(crumbs).getByRole("button", { name: "T-2026-007" });
  expect(crumb).toBeInTheDocument();
  expect(calls.callsTo("GET", `${API}/worksheets/1`)).toHaveLength(1);
  expect(calls.callsTo("GET", `${API}/worksheets/1/timeline`).length).toBeGreaterThanOrEqual(1);
  await user.click(crumb);
  expect(await screen.findByRole("heading", { level: 1, name: "T-2026-007" })).toBeInTheDocument();
  expect(window.location.search).toBe("?teacher=7");
});

it("tidies an address it does not understand", async () => {
  signIn();
  routes();
  window.history.replaceState(null, "", "/dashboard?teacher=abc&view=table");
  render(<Dashboard />);
  expect(await screen.findByText("50%")).toBeInTheDocument();
  expect(window.location.search).toBe("");
});

it("says when an address names a teacher who is not there", async () => {
  signIn();
  routes({ [`GET ${API}/teachers/99`]: respond(404, { error: { message: "找不到這位老師。" } }) });
  window.history.replaceState(null, "", "/dashboard?teacher=99");
  const user = userEvent.setup();
  render(<Dashboard />);
  expect(await screen.findByRole("alert")).toHaveTextContent("找不到這位老師。");
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("老師 #99");
  await user.click(screen.getByRole("button", { name: "回到總覽" }));
  expect(await screen.findByText("50%")).toBeInTheDocument();
  expect(window.location.search).toBe("");
});

it("folds the teacher list away in the graph, without adding a history step", async () => {
  signIn();
  routes();
  const user = userEvent.setup();
  render(<Dashboard />);
  await screen.findByText("50%");
  const start = window.history.length;
  await user.click(screen.getByRole("button", { name: "圖譜" }));
  expect(window.location.search).toBe("?view=graph");
  expect(window.history.length).toBe(start);
  expect(screen.queryByRole("complementary", { name: "老師" })).not.toBeInTheDocument();
  const folded = screen.getByRole("button", { name: "老師清單" });
  expect(folded).toHaveAttribute("aria-expanded", "false");
  await user.click(folded);
  expect(screen.getByRole("complementary", { name: "老師" })).toBeInTheDocument();
  const opened = screen.getByRole("button", { name: "收起老師清單" });
  expect(opened).toHaveAttribute("aria-expanded", "true");
  await user.click(screen.getByRole("button", { name: "清單" }));
  expect(screen.getByRole("complementary", { name: "老師" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "收起老師清單" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "老師清單" })).not.toBeInTheDocument();
});

it("searches teachers by research ID and keeps their cards short", async () => {
  signIn();
  routes();
  const user = userEvent.setup();
  render(<Dashboard />);
  const aside = await screen.findByRole("complementary", { name: "老師" });
  await within(aside).findByRole("button", { name: /T-2026-007/ });
  expect(within(aside).getByText("共 2 位")).toBeInTheDocument();
  const seven = within(aside).getByRole("button", { name: /T-2026-007/ });
  expect(seven).toHaveTextContent("年資 11 年");
  expect(seven).not.toHaveTextContent("TALIS");
  expect(within(aside).getByRole("button", { name: /X-9/ })).toHaveTextContent("年資未填");
  const search = within(aside).getByRole("searchbox", { name: "搜尋研究代號" });
  await user.type(search, "2026");
  expect(within(aside).getByText("找到 1 位")).toBeInTheDocument();
  expect(within(aside).getByRole("button", { name: /T-2026-007/ })).toBeInTheDocument();
  expect(within(aside).queryByRole("button", { name: /X-9/ })).not.toBeInTheDocument();
  await user.clear(search);
  await user.type(search, "zz");
  expect(within(aside).getByText("沒有符合的研究代號。")).toBeInTheDocument();
});

it("shows a teacher's full details at the top of their page", async () => {
  signIn();
  routes();
  const user = userEvent.setup();
  render(<Dashboard />);
  await user.click(await screen.findByRole("button", { name: /T-2026-007/ }));
  const facts = await screen.findByLabelText("老師資料");
  expect(facts).toHaveTextContent("3 份");
  expect(facts).toHaveTextContent("普高");
  expect(facts).toHaveTextContent("104 學年度起，離開 1 年 · 年資 11 年 · TALIS 6+ · VITAE 8-15 · 10 年以上");
});

it("sorts and searches the worksheet table", async () => {
  signIn();
  routes();
  const user = userEvent.setup();
  render(<Dashboard />);
  await user.click(await screen.findByRole("button", { name: /T-2026-007/ }));
  await screen.findByRole("button", { name: "Water cycle" });
  const titles = () => screen.getAllByRole("row").slice(1).map((row) => within(row).queryAllByRole("rowheader")[0]?.textContent);
  const rowText = (title: string): string => textOf(
    screen.getAllByRole("row").find((row) => within(row).queryAllByRole("rowheader")[0]?.textContent === title));
  expect(titles()).toEqual(["apple pie", "Rain", "Water cycle"]);
  expect(screen.getByRole("columnheader", { name: /建立時間/ })).toHaveAttribute("aria-sort", "descending");
  await user.click(screen.getByRole("button", { name: "標題" }));
  expect(titles()).toEqual(["apple pie", "Rain", "Water cycle"]);
  expect(screen.getByRole("columnheader", { name: /標題/ })).toHaveAttribute("aria-sort", "ascending");
  await user.click(screen.getByRole("button", { name: "標題" }));
  expect(titles()).toEqual(["Water cycle", "Rain", "apple pie"]);
  await user.click(screen.getByRole("button", { name: "AI 呼叫" }));
  expect(titles()).toEqual(["apple pie", "Water cycle", "Rain"]);
  await user.click(screen.getByRole("button", { name: "版本" }));
  expect(titles()).toEqual(["Rain", "Water cycle", "apple pie"]);
  expect(rowText("apple pie")).toContain("另推估 1");
  expect(rowText("Water cycle")).toContain("有範本");
  expect(rowText("Water cycle")).toContain("2026-10-01 09:00");
  expect(rowText("Rain")).toContain("已隱藏");
  const search = screen.getByRole("searchbox", { name: "搜尋標題" });
  await user.type(search, "RAIN");
  expect(titles()).toEqual(["Rain"]);
  expect(screen.getByText("符合 1 份，共 3 份")).toBeInTheDocument();
  await user.clear(search);
  await user.type(search, "zzz");
  expect(screen.getByText("沒有符合的標題。")).toBeInTheDocument();
});

it("groups the 製作歷程 by day with the time between steps, and filters by kind", async () => {
  signIn();
  routes();
  window.history.replaceState(null, "", "/dashboard?teacher=7&worksheet=1");
  const user = userEvent.setup();
  render(<Dashboard />);
  const firstDay = await screen.findByRole("heading", { level: 3, name: /2026-10-01（週四）/ });
  expect(firstDay).toHaveTextContent("3 筆");
  expect(screen.getByRole("heading", { level: 3, name: /2026-10-02（週五）/ })).toBeInTheDocument();
  const facts = screen.getByLabelText("學習單摘要");
  expect(facts).toHaveTextContent("首頁備課對話");
  expect(facts).toHaveTextContent("3 版");
  expect(facts).toHaveTextContent("2 次，另推估 1 次");
  expect(facts).toHaveTextContent("4 筆，歷時 1 天 1 小時");
  expect(facts).toHaveTextContent("有範本");
  const buttons = screen.getAllByRole("button", { expanded: false });
  expect(buttons).toHaveLength(4);
  expect(textOf(buttons[0])).toContain("09:00:00");
  expect(textOf(buttons[1])).toContain("09:07:00");
  expect(textOf(buttons[1])).toContain("+7 分");
  expect(textOf(buttons[2])).toContain("09:20:00");
  expect(textOf(buttons[2])).toContain("+13 分");
  expect(textOf(buttons[3])).toContain("10:00:00");
  expect(textOf(buttons[3])).toContain("+1 天");
  expect(buttons[3]?.querySelector(".research-gap")).toHaveClass("is-pause");
  expect(buttons[1]?.querySelector(".research-gap")).not.toHaveClass("is-pause");
  const kinds = screen.getByRole("group", { name: "顯示種類" });
  expect(within(kinds).getByRole("button", { name: "全部 4" })).toHaveAttribute("aria-pressed", "true");
  expect(within(kinds).getByRole("button", { name: "AI 呼叫 2" })).toBeInTheDocument();
  expect(within(kinds).getByRole("button", { name: "老師操作 1" })).toBeInTheDocument();
  expect(within(kinds).getByRole("button", { name: "學習單版本 1" })).toBeInTheDocument();
  await user.click(within(kinds).getByRole("button", { name: "AI 呼叫 2" }));
  const filtered = screen.getAllByRole("button", { expanded: false });
  expect(filtered).toHaveLength(2);
  expect(textOf(filtered[1])).toContain("+1 天");
  expect(screen.getByRole("heading", { level: 3, name: /2026-10-01（週四）/ })).toHaveTextContent("1 筆");
  await user.click(within(kinds).getByRole("button", { name: "全部 4" }));
  expect(screen.getAllByRole("button", { expanded: false })).toHaveLength(4);
});

it("copies a prompt and the model's answer", async () => {
  signIn();
  routes();
  window.history.replaceState(null, "", "/dashboard?teacher=7&worksheet=1");
  const user = userEvent.setup();
  render(<Dashboard />);
  await user.click(await screen.findByRole("button", { name: /AI 呼叫.*推估/ }));
  expect(await screen.findByText("System text")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "複製系統提示詞" }));
  expect(await navigator.clipboard.readText()).toBe("System text");
  expect(await screen.findByRole("button", { name: "已複製系統提示詞" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "複製模型回應" }));
  expect(await navigator.clipboard.readText()).toBe(JSON.stringify({ text: "Answer" }, null, 2));
  const write = vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));
  await user.click(screen.getByRole("button", { name: "複製使用者提示詞" }));
  expect(await screen.findByRole("button", { name: "無法複製使用者提示詞" })).toBeInTheDocument();
  // Where the clipboard API is refused (some embedded pages), copying the selected text still works.
  const execCommand = vi.fn(() => true);
  Object.defineProperty(document, "execCommand", { value: execCommand, configurable: true });
  try {
    await user.click(screen.getByRole("button", { name: "無法複製使用者提示詞" }));
    expect(await screen.findByRole("button", { name: "已複製使用者提示詞" })).toBeInTheDocument();
    expect(execCommand).toHaveBeenCalledWith("copy");
    expect(document.querySelector("textarea")).toBeNull();
  } finally {
    Reflect.deleteProperty(document, "execCommand");
  }
  write.mockRestore();
});

it("reads every page of the teacher list", async () => {
  signIn();
  const calls = routes({
    [`GET ${API}/teachers`]: (call: MockCall) => {
      const offset = Number(queryOf(call).offset);
      return offset === 0
        ? { next_offset: 100, items: Array.from({ length: 100 }, (_, i) => ({ id: 100 + i, research_id: `T-${100 + i}`, school_track: "general", worksheet_count: 0 })) }
        : { next_offset: null, items: [T7] };
    },
  });
  render(<Dashboard />);
  const aside = await screen.findByRole("complementary", { name: "老師" });
  expect(await within(aside).findByText("共 101 位")).toBeInTheDocument();
  expect(within(aside).getByRole("button", { name: /T-2026-007/ })).toBeInTheDocument();
  const list = calls.callsTo("GET", `${API}/teachers`);
  expect(list).toHaveLength(2);
  expect(list.map((call) => queryOf(call).offset)).toEqual(["0", "100"]);
  expect(list.map((call) => queryOf(call).limit)).toEqual(["100", "100"]);
});

it("comes back to the same place after signing in", async () => {
  window.history.replaceState(null, "", "/dashboard?teacher=7");
  mockApi({ "GET /api/auth/config": { google: true, registration_open: true } });
  render(<Dashboard />);
  const link = await screen.findByRole("link", { name: /Google/ });
  expect(link).toHaveAttribute("href", "/api/auth/google/start?next=%2Fdashboard%3Fteacher%3D7");
});

const PENDING = { consent: "pending", consent_at: null, consent_version: null, exportable: false };
const DECLINED = { consent: "declined", consent_at: "2026-12-26T17:00:00Z", consent_version: 2, exportable: false };

it("shows each teacher's answer on research use and tags the ones who cannot be exported", async () => {
  signIn();
  const agreed = { ...T7, consent: "agreed", consent_at: "2026-12-20T02:00:00Z", consent_version: 1, exportable: true };
  const declined = { ...T9, ...DECLINED };
  routes({
    [`GET ${API}/teachers`]: { next_offset: null, items: [agreed, declined] },
    [`GET ${API}/teachers/7`]: agreed,
    [`GET ${API}/teachers/9`]: declined,
    [`GET ${API}/teachers/9/worksheets`]: { next_offset: null, items: [] },
  });
  const user = userEvent.setup();
  render(<Dashboard />);
  const seven = await screen.findByRole("button", { name: /T-2026-007/ });
  const nine = screen.getByRole("button", { name: /X-9/ });
  expect(seven).not.toHaveTextContent("不能匯出");
  expect(within(nine).getByText("不能匯出")).toHaveClass("research-tag");
  await user.click(seven);
  expect(await screen.findByLabelText("老師資料")).toHaveTextContent("研究同意同意（第 1 版，2026/12/20）");
  await user.click(nine);
  expect(await screen.findByText("不同意（第 2 版，2026/12/27）")).toBeInTheDocument();
});

it("leaves consent out for a server that does not send it", async () => {
  signIn();
  routes();
  window.history.replaceState(null, "", "/dashboard?teacher=7");
  render(<Dashboard />);
  expect(await screen.findByLabelText("老師資料")).not.toHaveTextContent("研究同意");
  expect(screen.queryByText("不能匯出")).not.toBeInTheDocument();
});

it.each([
  [PENDING, "這位老師還沒有回答是否同意研究使用，所以不能下載。"],
  [DECLINED, "這位老師沒有同意把資料用於研究，所以不能下載。"],
])("says why a teacher's CoRe records and 歷程 cannot be downloaded: %j", async (answer, reason) => {
  signIn();
  routes({
    [`GET ${API}/teachers/7`]: { ...T7, ...answer },
    [`GET ${API}/teachers/7/core-assists`]: { next_offset: null, items: [] },
    [`GET ${API}/worksheets/1`]: { ...RECORD, exportable: false },
  });
  window.history.replaceState(null, "", "/dashboard?teacher=7&section=core");
  const user = userEvent.setup();
  render(<Dashboard />);
  expect(await screen.findByText(reason)).toBeInTheDocument();
  expect(screen.queryByText("下載 CoRe 紀錄")).not.toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "學習單" }));
  await user.click(await screen.findByRole("button", { name: "Water cycle" }));
  await screen.findByRole("heading", { level: 2, name: "製作歷程" });
  expect(await screen.findByText(reason)).toBeInTheDocument();
  expect(screen.queryByText("下載歷程")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "從頭下載" })).not.toBeInTheDocument();
  // Looking is unchanged.
  expect(await screen.findByRole("heading", { level: 3, name: /2026-10-01/ })).toBeInTheDocument();
});

it("goes by the worksheet's own record when it is opened by address", async () => {
  signIn();
  routes({ [`GET ${API}/worksheets/1`]: { ...RECORD, exportable: false } });
  window.history.replaceState(null, "", "/dashboard?worksheet=1");
  render(<Dashboard />);
  expect(await screen.findByText("這位老師沒有同意研究使用，或還沒有回答，所以不能下載。")).toBeInTheDocument();
  expect(screen.queryByText("下載歷程")).not.toBeInTheDocument();
});

it("shows the server's reason when it refuses a download the page offered", async () => {
  signIn();
  const refusal = "這位老師沒有同意把資料用於研究，所以不能匯出。";
  routes({
    [`GET ${API}/worksheets/1`]: { ...RECORD, exportable: true },
    [`GET ${API}/worksheets/1/export`]: respond(409, { error: { message: refusal } }),
  });
  window.history.replaceState(null, "", "/dashboard?worksheet=1");
  const user = userEvent.setup();
  render(<Dashboard />);
  await user.click(await screen.findByText("下載歷程"));
  await user.click(screen.getByRole("button", { name: "從頭下載" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(refusal);
});
