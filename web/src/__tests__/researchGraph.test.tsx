import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { Dashboard } from "../research/Dashboard";
import type { Graph } from "../research/graphModel";
import { mockApi, queryOf, respond, signIn, type MockCall } from "../test/mockApi";
import { stubDownload } from "../test/download";
import { GRAPH, edge, node } from "../test/fixtures/researchGraph";

const API = "/api/research";
const day = (d: number) => `2026-09-0${d}T02:00:00Z`;

/** T-07's graph: their work, the remix T-08 made of it, and T-08. */
const TEACHER_GRAPH: Graph = {
  nodes: GRAPH.nodes.filter((n) => n.id !== "worksheet:22"),
  edges: GRAPH.edges.filter((e) => e.target !== "worksheet:22"),
};
/** Rain remix's line: made on 5 Sep from Water cycle (2 Sep, from River text on 1 Sep); a 課堂活動
 *  was planned from it on 9 Sep. */
const SHEET_GRAPH: Graph = {
  nodes: [
    node("teacher:7", "teacher", "T-07", 7, false, day(1)),
    node("teacher:8", "teacher", "T-08", 8, false, day(1)),
    node("material:30", "own_material", "River text", 7, false, day(1)),
    node("worksheet:20", "worksheet", "Water cycle", 7, false, day(2)),
    node("worksheet:21", "worksheet", "Rain remix", 8, false, day(5)),
    node("activity:40", "activity", "Rain dance", 8, false, day(9)),
  ],
  edges: [
    edge("teacher:7", "material:30", "own", day(1)),
    edge("teacher:7", "worksheet:20", "own", day(2)),
    edge("worksheet:20", "material:30", "use", day(2)),
    edge("teacher:8", "worksheet:21", "own", day(5)),
    edge("worksheet:21", "worksheet:20", "remix", day(5)),
    edge("teacher:8", "activity:40", "own", day(9)),
    edge("activity:40", "worksheet:21", "plan", day(9)),
  ],
};

function graphFor(call: MockCall) {
  const query = queryOf(call);
  if (query.scope === "teacher" && query.id === "7") return TEACHER_GRAPH;
  if (query.scope === "worksheet" && query.id === "21") return SHEET_GRAPH;
  return GRAPH;
}

function open(extra: Parameters<typeof mockApi>[0] = {}) {
  signIn();
  const calls = mockApi({
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: { teachers: 2, worksheets: 3, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {} },
    [`GET ${API}/teachers`]: { next_offset: null, items: [] },
    [`GET ${API}/graph`]: graphFor,
    [`GET ${API}/teachers/7`]: { id: 7, research_id: "T-07", school_track: "general", worksheet_count: 0 },
    [`GET ${API}/teachers/8`]: { id: 8, research_id: "T-08", school_track: "general", worksheet_count: 1 },
    [`GET ${API}/teachers/7/worksheets`]: { next_offset: null, items: [] },
    [`GET ${API}/worksheets/21`]: {
      id: 21, teacher_id: 8, teacher_research_id: "T-08", title: "Rain remix", entry: "community_remix",
      prep_entry: null, has_template: false, created_at: "2026-09-09T02:00:00Z", deleted_at: null,
      version_count: 1, model_count: 0, estimated_model_count: 0,
    },
    [`GET ${API}/worksheets/21/timeline`]: { next_offset: null, items: [] },
    ...extra,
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
  const { calls, user } = open();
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
  // The teacher's level opens on the graph too, about T-07 and already showing their summary.
  expect(await screen.findByRole("heading", { level: 1, name: "T-07" })).toBeInTheDocument();
  const mine = await screen.findByRole("group", { name: /知識圖譜/ });
  expect(calls.callsTo("GET", `${API}/graph`).map((call) => queryOf(call))).toEqual([
    { scope: "all" }, { scope: "teacher", id: "7" },
  ]);
  const detail = screen.getByRole("complementary", { name: "詳情" });
  expect(within(detail).getByRole("heading", { name: "T-07" })).toBeInTheDocument();
  expect(within(detail).queryByRole("button", { name: "看這位老師" })).not.toBeInTheDocument();
  // A fresh graph: the filters set on the overview do not carry over.
  expect(within(mine).getByRole("button", { name: "單元：Weather（T-07）" })).toBeInTheDocument();

  await user.click(screen.getByRole("button", { name: "清單" }));
  expect(await screen.findByText("這位老師目前沒有學習單紀錄。")).toBeInTheDocument();
});

it("opens a worksheet's line, steps back in time and jumps to its 製作歷程", async () => {
  const { calls, user } = open();
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  const overview = await screen.findByRole("group", { name: /知識圖譜/ });
  await user.click(within(overview).getByRole("button", { name: "學習單：Rain remix（T-08）" }));
  await user.click(screen.getByRole("button", { name: "看脈絡圖" }));

  expect(await screen.findByRole("heading", { level: 1, name: "Rain remix" })).toBeInTheDocument();
  await screen.findByText("顯示 6 個點、7 條線");
  expect(queryOf(calls.callsTo("GET", `${API}/graph`).at(-1)!)).toEqual({ scope: "worksheet", id: "21" });
  const crumbs = screen.getByRole("navigation", { name: "所在位置" });
  expect(within(crumbs).getByRole("button", { name: "T-08" })).toBeInTheDocument();
  expect(window.location.search).toBe("?teacher=8&worksheet=21&view=graph");
  const detail = screen.getByRole("complementary", { name: "詳情" });
  expect(within(detail).getByRole("heading", { name: "Rain remix" })).toBeInTheDocument();
  expect(within(detail).queryByRole("button", { name: "看脈絡圖" })).not.toBeInTheDocument();

  // Stops on 1, 2, 5 and 9 September: on the 2nd only Water cycle, its text and the teachers exist.
  const slider = screen.getByRole("slider", { name: "顯示到" });
  expect(slider).toHaveValue("3");
  expect(screen.getByText("2026-09-09（全部）")).toBeInTheDocument();
  fireEvent.change(slider, { target: { value: "1" } });
  expect(screen.getByText("2026-09-02 為止")).toBeInTheDocument();
  expect(screen.getByText("顯示 4 個點、3 條線")).toBeInTheDocument();
  const line = screen.getByRole("group", { name: /知識圖譜/ });
  expect(within(line).queryByRole("button", { name: /Rain remix/ })).not.toBeInTheDocument();
  fireEvent.change(slider, { target: { value: "2" } });
  expect(screen.getByText("顯示 5 個點、5 條線")).toBeInTheDocument();
  fireEvent.change(slider, { target: { value: "3" } });

  await user.click(within(detail).getByRole("button", { name: "看製作歷程" }));
  expect(await screen.findByRole("heading", { level: 2, name: "製作歷程" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "清單" })).toHaveAttribute("aria-pressed", "true");
  expect(await screen.findByText("目前沒有製作歷程。")).toBeInTheDocument();
  expect(calls.callsTo("GET", `${API}/worksheets/21/timeline`)).toHaveLength(1);
});

it("logs a downloaded picture of the graph before saving it, and saves nothing when the log fails", async () => {
  const { createObjectURL, click } = stubDownload("blob:graph");
  let refuse = false;
  const { calls, user } = open({
    [`POST ${API}/graph/exports`]: () => refuse ? respond(503, { error: { code: "unavailable", message: "研究資料庫暫時無法使用。" } }) : { id: 1 },
  });
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  await screen.findByRole("group", { name: /知識圖譜/ });
  await user.click(screen.getByRole("checkbox", { name: "只看跨老師的關係" }));
  await user.click(screen.getByRole("button", { name: "下載 SVG" }));

  await vi.waitFor(() => expect(click).toHaveBeenCalledTimes(1));
  const logged = calls.callsTo("POST", `${API}/graph/exports`);
  expect(logged).toHaveLength(1);
  const body = logged[0]?.body as Record<string, unknown>;
  expect(body).toMatchObject({
    scope: "all", format: "svg", nodes: 4, edges: 3,
    filters: {
      until: null, cross_only: true, show_deleted: false, exportable_only: false, hidden_nodes: [], hidden_edges: [],
    },
  });
  expect(body.sha256).toMatch(/^[0-9a-f]{64}$/);
  // The checksum is the saved file's.
  const saved = createObjectURL.mock.calls[0]?.[0];
  expect(saved?.type).toBe("image/svg+xml");
  const text = await saved!.text();
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));
  expect(Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("")).toBe(body.sha256);
  expect(text).toContain("<title>知識圖譜</title>");
  expect(text).toContain("Rain remix");
  expect(text).not.toContain("tabindex");

  refuse = true;
  await user.click(screen.getByRole("button", { name: "下載 SVG" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("研究資料庫暫時無法使用。");
  expect(calls.callsTo("POST", `${API}/graph/exports`)).toHaveLength(2);
  expect(click).toHaveBeenCalledTimes(1);
});

it("keeps teachers who cannot be exported out of a downloaded picture", async () => {
  const { createObjectURL, click } = stubDownload("blob:graph");
  const { calls, user } = open({
    [`GET ${API}/graph`]: { ...GRAPH, nodes: GRAPH.nodes.map((n) => ({ ...n, exportable: n.teacher_id !== 8 })) },
    [`POST ${API}/graph/exports`]: { id: 1 },
  });
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  const graph = await screen.findByRole("group", { name: /知識圖譜/ });
  const reason = "圖上有不能匯出的老師，先勾「只看可以匯出的」再下載。";
  expect(within(graph).getByRole("button", { name: "老師：T-08" })).toBeInTheDocument();
  expect(screen.getByText(reason)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "下載 SVG" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "下載 PNG" })).toBeDisabled();

  await user.click(screen.getByRole("checkbox", { name: "只看可以匯出的" }));
  expect(screen.getByText("顯示 3 個點、2 條線")).toBeInTheDocument();
  expect(screen.queryByText(reason)).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "下載 PNG" })).toBeEnabled();
  await user.click(screen.getByRole("button", { name: "下載 SVG" }));
  await vi.waitFor(() => expect(click).toHaveBeenCalledTimes(1));
  expect(calls.callsTo("POST", `${API}/graph/exports`)[0]?.body).toMatchObject({
    nodes: 3, edges: 2, filters: { exportable_only: true },
  });
  const text = await createObjectURL.mock.calls[0]![0].text();
  expect(text).toContain("Water cycle");
  expect(text).not.toContain("T-08");
  expect(text).not.toContain("Rain remix");

  await user.click(screen.getByRole("checkbox", { name: "只看可以匯出的" }));
  expect(screen.getByRole("button", { name: "下載 SVG" })).toBeDisabled();
});

it("offers no such filter when every point can be exported", async () => {
  const { user } = open();
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  await screen.findByRole("group", { name: /知識圖譜/ });
  expect(screen.queryByRole("checkbox", { name: "只看可以匯出的" })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "下載 SVG" })).toBeEnabled();
});
