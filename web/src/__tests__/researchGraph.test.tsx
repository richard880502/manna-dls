import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { Dashboard } from "../research/Dashboard";
import type { Graph } from "../research/graphModel";
import { mockApi, signIn } from "../test/mockApi";

const API = "/api/research";
const AT = "2026-11-01T00:00:00Z";
const node = (id: string, kind: Graph["nodes"][number]["kind"], label: string, teacher: number | null, deleted = false) =>
  ({ id, kind, label, teacher_id: teacher, created_at: AT, deleted });
const edge = (source: string, target: string, kind: Graph["edges"][number]["kind"]) =>
  ({ source, target, kind, created_at: AT });

const GRAPH: Graph = {
  nodes: [
    node("teacher:7", "teacher", "T-07", 7),
    node("teacher:8", "teacher", "T-08", 8),
    node("worksheet:20", "worksheet", "Water cycle", 7),
    node("worksheet:21", "worksheet", "Rain remix", 8),
    node("worksheet:22", "worksheet", "Old draft", 7, true),
    node("unit:10", "unit", "Weather", 7),
  ],
  edges: [
    edge("teacher:7", "worksheet:20", "own"),
    edge("teacher:8", "worksheet:21", "own"),
    edge("teacher:7", "worksheet:22", "own"),
    edge("teacher:7", "unit:10", "own"),
    edge("worksheet:21", "worksheet:20", "remix"),
  ],
};

function open() {
  signIn();
  const calls = mockApi({
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: { teachers: 2, worksheets: 3, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {} },
    [`GET ${API}/teachers`]: { next_offset: null, items: [] },
    [`GET ${API}/graph`]: GRAPH,
    [`GET ${API}/teachers/7/worksheets`]: { next_offset: null, items: [] },
  });
  render(<Dashboard />);
  return { calls, user: userEvent.setup() };
}

it("switches the overview to the graph and opens a point's relations from the keyboard", async () => {
  const { calls, user } = open();
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  const graph = await screen.findByRole("group", { name: /知識圖譜/ });
  expect(calls.callsTo("GET", `${API}/graph`)).toHaveLength(1);
  expect(screen.getByText("顯示 5 個點、4 條線")).toBeInTheDocument();
  // Deleted work is hidden until asked for.
  expect(within(graph).queryByRole("button", { name: /Old draft/ })).not.toBeInTheDocument();
  await user.click(screen.getByLabelText("顯示已刪除的"));
  expect(within(graph).getByRole("button", { name: "學習單：Old draft（T-07）（已刪除）" })).toBeInTheDocument();
  expect(screen.getByText("顯示 6 個點、5 條線")).toBeInTheDocument();

  const sheet = within(graph).getByRole("button", { name: "學習單：Water cycle（T-07）" });
  sheet.focus();
  await user.keyboard("{Enter}");
  const detail = screen.getByRole("complementary", { name: "詳情" });
  expect(within(detail).getByRole("heading", { name: "Water cycle" })).toBeInTheDocument();
  expect(within(detail).getByText("被改編 1 次")).toBeInTheDocument();
  const remix = within(detail).getByRole("button", { name: /Rain remix.*跨老師/ });
  await user.click(remix);
  expect(within(detail).getByRole("heading", { name: "Rain remix" })).toBeInTheDocument();
});

it("filters, searches, shows only cross-teacher links and opens a teacher from the graph", async () => {
  const { user } = open();
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  const graph = await screen.findByRole("group", { name: /知識圖譜/ });

  await user.type(screen.getByRole("searchbox", { name: "搜尋" }), "rain");
  expect(screen.getByText("找到 1 個")).toBeInTheDocument();
  await user.clear(screen.getByRole("searchbox", { name: "搜尋" }));

  await user.click(screen.getByText("顯示哪些種類"));
  await user.click(screen.getByRole("checkbox", { name: "單元" }));
  expect(within(graph).queryByRole("button", { name: /Weather/ })).not.toBeInTheDocument();

  await user.click(screen.getByRole("checkbox", { name: "只看跨老師的關係" }));
  expect(screen.getByText("顯示 4 個點、3 條線")).toBeInTheDocument();

  await user.click(within(graph).getByRole("button", { name: "老師：T-07" }));
  await user.click(screen.getByRole("button", { name: "看這位老師" }));
  expect(await screen.findByRole("heading", { level: 1, name: "T-07" })).toBeInTheDocument();
  expect(await screen.findByText("這位老師目前沒有學習單紀錄。")).toBeInTheDocument();
});
