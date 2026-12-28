import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { Dashboard } from "../research/Dashboard";
import { blockText, placeSearch, readPlace } from "../research/dashboardModel";
import { mockApi, queryOf, respond, signIn, type MockCall } from "../test/mockApi";
import { stubDownload } from "../test/download";

const API = "/api/research";
const adoption = (id: number, extra: Record<string, unknown>) => ({
  id, adopter_research_id: `T-B${id}`, adopter_exportable: true, author_research_id: "T-A", author_exportable: true,
  copy_id: 80 + id, block_id: "b2", block_title: "Because of", source_id: 8, source_title: "Cause and effect",
  source_version_no: 4, source_block_id: "b7", process_version_no: 1, items_available: 2, own_items_available: 1,
  state: "unopened", adopted_at: "2026-12-08T01:00:00Z", first_opened_at: null, ...extra,
});
const OPENED = adoption(1, { state: "opened", first_opened_at: "2026-12-10T01:30:00Z" });
const UNOPENED = adoption(2, { adopter_exportable: false });
const NONE = adoption(3, { state: "none", block_title: null, items_available: 0, own_items_available: 0 });
const SUMMARY = { adoptions: 5, none: 2, unopened: 1, opened: 2, open_rate: 2 / 3 };
const block = (prompt: string) => ({ id: "b2", title: "Because of", items: [{ prompt }] });
const DETAIL = {
  ...OPENED,
  items: [
    { item_id: 1, group_label: "單元想法｜因果", label: "5. 學生可能怎麼想或誤解？", own: true,
      parts: [{ block_id: null, heading: null, text: "They copy the word bank." }] },
    { item_id: 2, group_label: "備課對話", label: "第 2 則｜Manna 的回應", own: false,
      parts: [{ block_id: "b7", heading: "B. Because of", text: "Try a hint card." }] },
  ],
  edits: [
    { version_no: 2, cause: "edit", at: "2026-12-09T01:00:00Z", automatic: false, after_opening: false,
      before: block("Use the word bank."), after: block("Write the phrase.") },
    { version_no: 3, cause: "pictures", at: "2026-12-11T01:00:00Z", automatic: false, after_opening: true,
      before: block("Write the phrase."), after: { ...block("Write the phrase."), image_slots: [{}] } },
  ],
  words: [
    { source: "comment", whole_worksheet: false, at: "2026-12-11T02:00:00Z", reason: null,
      text: "Students still build the phrase.", after_opening: true },
    { source: "chat", whole_worksheet: true, at: "2026-12-11T03:00:00Z", reason: null, text: "Make it shorter.", after_opening: true },
  ],
  reason_reuse: "待判讀",
};

function open(extra: Parameters<typeof mockApi>[0] = {}) {
  signIn();
  window.history.replaceState(null, "", "/dashboard?view=explanations");
  const calls = mockApi({
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: {
      teachers: 1, worksheets: 0, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {},
    },
    [`GET ${API}/teachers`]: { next_offset: null, items: [] },
    [`GET ${API}/explanations`]: (call: MockCall) => {
      const state = queryOf(call).state;
      const rows = [OPENED, UNOPENED, NONE];
      return { summary: SUMMARY, next_offset: null, items: state ? rows.filter((row) => row.state === state) : rows };
    },
    [`GET ${API}/explanations/1`]: DETAIL,
    ...extra,
  });
  render(<Dashboard />);
  return calls;
}

it("counts the adoptions, lists them and filters by state", async () => {
  const calls = open();
  const user = userEvent.setup();
  const table = await screen.findByRole("table");
  expect(screen.getByRole("button", { name: "採用與說明" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText(/採用 5 題，有說明 3 題，已開啟 2 題，開啟率 67%/)).toHaveTextContent("無說明可開的 2 題不算進開啟率");
  const [, opened, unopened, none] = within(table).getAllByRole("row");
  expect(opened).toHaveTextContent("T-B1");
  expect(opened).toHaveTextContent("T-A｜Cause and effect 第 4 版");
  expect(opened).toHaveTextContent("已開啟2026-12-10 09:30");
  expect(unopened).toHaveTextContent("有說明，尚未開啟—");
  expect(unopened).toHaveTextContent("不能匯出");
  expect(none).toHaveTextContent("無說明可開");
  expect(none).toHaveTextContent("b2");

  await user.click(within(screen.getByRole("group", { name: "狀態" })).getByRole("button", { name: "無說明可開" }));
  await waitFor(() => expect(screen.queryByText("T-B1")).not.toBeInTheDocument());
  expect(await screen.findByText("T-B3")).toBeInTheDocument();
  expect(calls.callsTo("GET", `${API}/explanations`).at(-1)?.url).toContain("state=none&offset=0&limit=30");
});

it("opens a row: what could be read, the edits before and after, the teacher's words, and no verdict", async () => {
  open({ [`GET ${API}/worksheets/81`]: respond(404, { error: { message: "找不到這份學習單。" } }) });
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "T-B1" }));
  expect(await screen.findByText("理由是否沿用：待判讀")).toBeInTheDocument();
  expect(screen.getByText(/「已開啟」只表示說明曾經顯示在畫面上/)).toBeInTheDocument();
  expect(screen.getByText("They copy the word bank.").closest("li")).toHaveTextContent("作者的說明");
  expect(screen.getByText(/Try a hint card/).closest("li")).toHaveTextContent("不算說明");
  const edit = screen.getByText(/Use the word bank/).closest("li")!;
  expect(edit).toHaveTextContent("第 2 版｜手動編輯");
  expect(edit).toHaveTextContent("開啟說明前");
  expect(within(edit).getByText(/Write the phrase/)).toBeInTheDocument();
  expect(screen.getByText(/題目文字沒有變/).closest("li")).toHaveTextContent("第 3 版｜圖片");
  const note = screen.getByText("Students still build the phrase.").closest("li")!;
  expect(note).toHaveTextContent("註記");
  expect(note).toHaveTextContent("開啟說明後");
  expect(note).not.toHaveTextContent("針對整份學習單");
  expect(screen.getByText("Make it shorter.").closest("li")).toHaveTextContent("針對整份學習單");
  await user.click(screen.getByRole("button", { name: "看這份副本的製作歷程" }));
  expect(window.location.search).toBe("?worksheet=81");
});

it("shows no rate when no adoption had an explanation", async () => {
  open({ [`GET ${API}/explanations`]: {
    summary: { adoptions: 1, none: 1, unopened: 0, opened: 0, open_rate: null }, items: [NONE], next_offset: null,
  } });
  expect(await screen.findByText(/採用 1 題，有說明 0 題，已開啟 0 題，開啟率 —/)).toBeInTheDocument();
});

it("downloads the adoptions in the chosen format, and shows why the server refuses", async () => {
  const { createObjectURL } = stubDownload("blob:explanations");
  const calls = open({ [`GET ${API}/explanations/export`]: (call: MockCall) =>
    queryOf(call).format === "xlsx" ? respond(200, "file", { "x-next-offset": "200", "x-content-sha256": "abc123" })
      : respond(409, { error: { message: "接手教師都沒有同意把資料用於研究，或還沒有回答，所以不能匯出。" } }) });
  const user = userEvent.setup();
  await user.click(await screen.findByText("下載採用與說明"));
  await user.click(screen.getByRole("button", { name: "從頭下載" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("接手教師都沒有同意");
  await user.selectOptions(screen.getByLabelText(/格式/), "xlsx");
  await user.click(screen.getByRole("button", { name: "從頭下載" }));
  expect(await screen.findByText("abc123")).toBeInTheDocument();
  expect(calls.callsTo("GET", `${API}/explanations/export`).at(-1)?.url).toContain("format=xlsx&offset=0&limit=200");
  expect(createObjectURL).toHaveBeenCalledTimes(1);
});

it("keeps the view in the address", () => {
  expect(readPlace("?view=explanations").view).toBe("explanations");
  expect(placeSearch({ teacher: null, worksheet: null, view: "explanations", section: "worksheets" })).toBe("?view=explanations");
});

it("writes a stored 大題 as lines to compare", () => {
  expect(blockText(null)).toBe("");
  expect(blockText({
    enabled: false, title: "Because of", instructions: "Finish each sentence.", teacher_notes: "Give them time.",
    vocabulary: [{ word: "delay" }, { word: "storm" }],
    scaffolds: [{ kind: "Hint card", content: "noun phrase", steps: ["Find the noun."] }],
    items: [{ prompt: "The game stopped ___.", options: ["because of rain", "because rain"], answer: "because of rain", hint: "" }],
  })).toBe([
    "（這一大題已關閉，不會印出來）", "Because of", "Finish each sentence.", "字詞：delay、storm",
    "Hint card：noun phrase／Find the noun.", "1. The game stopped ___.", "   - because of rain", "   - because rain",
    "   答案：because of rain", "教師備註：Give them time.",
  ].join("\n"));
});
