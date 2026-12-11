import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { Dashboard } from "../research/Dashboard";
import type { Graph3DProps } from "../research/Graph3D";
import type { Graph } from "../research/graphModel";
import { mockApi, respond, signIn } from "../test/mockApi";

// jsdom has no WebGL. A stand-in for the 3D canvas draws each point as a button, keeps the last
// props it was given and answers the view's reset and snapshot.
const seen = vi.hoisted(() => ({ props: null as Graph3DProps | null, resets: 0 }));
vi.mock("../research/Graph3D", async () => {
  const { useImperativeHandle } = await import("react");
  return {
    default: function Graph3DStandIn(props: Graph3DProps) {
      seen.props = props;
      useImperativeHandle(props.ref, () => ({
        reset: () => { seen.resets += 1; },
        snapshot: async () => new Uint8Array([137, 80, 78, 71]),
      }), []);
      return (
        <div role="application" aria-label="立體知識圖譜">
          {props.nodes.map((node) => (
            <button
              key={node.id}
              type="button"
              onClick={() => props.onSelect(node.id)}
              onMouseEnter={(ev) => props.onHover(node, ev.clientX, ev.clientY)}
            >
              {node.label}
            </button>
          ))}
        </div>
      );
    },
  };
});

const API = "/api/research";
const AT = "2026-11-01T00:00:00Z";
const DIMENSION_KEY = "manna.research.graphDimension";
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

function open(extra: Parameters<typeof mockApi>[0] = {}) {
  signIn();
  const calls = mockApi({
    ...extra,
    [`GET ${API}/session`]: { research_id: "PI-001", expires_at: new Date(Date.now() + 60_000).toISOString() },
    [`GET ${API}/overview`]: { teachers: 2, worksheets: 3, model_calls: 0, estimated_calls: 0, adopted: 0, reviewed: 0, entries: {} },
    [`GET ${API}/teachers`]: { next_offset: null, items: [] },
    [`GET ${API}/graph`]: GRAPH,
  });
  const view = render(<Dashboard />);
  return { calls, view, user: userEvent.setup() };
}

const shown = () => {
  if (!seen.props) throw new Error("the 3D view was not drawn");
  return seen.props;
};

beforeEach(() => {
  window.localStorage.clear();
  seen.props = null;
  seen.resets = 0;
});

it("turns the graph to 3D with the same filters, search and detail panel, and remembers the choice", async () => {
  const { view, user } = open();
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  await screen.findByRole("group", { name: /知識圖譜/ });
  expect(screen.getByRole("button", { name: "平面" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.queryByLabelText("自動旋轉")).not.toBeInTheDocument();

  await user.click(screen.getByRole("button", { name: "立體" }));
  const canvas = await screen.findByRole("application", { name: "立體知識圖譜" });
  expect(screen.queryByRole("group", { name: /知識圖譜/ })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "立體" })).toHaveAttribute("aria-pressed", "true");
  expect(window.localStorage.getItem(DIMENSION_KEY)).toBe("3d");
  // The whole scope is laid out; the filters decide what is drawn.
  expect(shown().plan.mode).toBe("overview");
  expect(shown().scope.nodes).toHaveLength(6);
  expect(shown().nodes.map((n) => n.id)).not.toContain("worksheet:22");
  expect(screen.getByText("顯示 5 個點、4 條線")).toBeInTheDocument();
  await user.click(screen.getByLabelText("顯示已刪除的"));
  expect(shown().nodes.map((n) => n.id)).toContain("worksheet:22");

  await user.type(screen.getByRole("searchbox"), "Rain");
  expect([...shown().matches]).toEqual(["worksheet:21"]);
  await user.clear(screen.getByRole("searchbox"));

  fireEvent.mouseEnter(within(canvas).getByRole("button", { name: "Water cycle" }));
  expect(screen.getByRole("tooltip")).toHaveTextContent("Water cycle");
  await user.click(within(canvas).getByRole("button", { name: "Water cycle" }));
  const detail = screen.getByRole("complementary", { name: "詳情" });
  expect(within(detail).getByRole("heading", { name: "Water cycle" })).toBeInTheDocument();
  expect(shown().selected).toBe("worksheet:20");
  // The selected point and its neighbours are the ones not faded.
  expect([...shown().highlight].sort()).toEqual(["teacher:7", "worksheet:20", "worksheet:21"]);

  await user.click(screen.getByRole("button", { name: "重設視角" }));
  expect(seen.resets).toBe(1);
  await user.click(screen.getByLabelText("自動旋轉"));
  expect(shown().autoRotate).toBe(true);

  // Opened again, the graph comes up in 3D; turning it back to 2D is remembered too.
  view.unmount();
  open();
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  await screen.findByRole("application", { name: "立體知識圖譜" });
  await user.click(screen.getByRole("button", { name: "平面" }));
  expect(await screen.findByRole("group", { name: /知識圖譜/ })).toBeInTheDocument();
  expect(window.localStorage.getItem(DIMENSION_KEY)).toBe("2d");
});

it("downloads the 3D view as a PNG, logged as a picture of the 3D view; SVG is only for the flat graph", async () => {
  const createObjectURL = vi.fn<(blob: Blob) => string>(() => "blob:graph");
  const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
  const [originalCreate, originalRevoke] = [URL.createObjectURL, URL.revokeObjectURL];
  URL.createObjectURL = createObjectURL;
  URL.revokeObjectURL = vi.fn();
  try {
    window.localStorage.setItem(DIMENSION_KEY, "3d");
    const { calls, user } = open({ [`POST ${API}/graph/exports`]: { id: 1 } });
    await user.click(await screen.findByRole("button", { name: "圖譜" }));
    await screen.findByRole("application", { name: "立體知識圖譜" });
    expect(screen.getByRole("button", { name: "下載 SVG" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "下載 PNG" }));
    await vi.waitFor(() => expect(click).toHaveBeenCalledTimes(1));
    const logged = calls.callsTo("POST", `${API}/graph/exports`);
    expect(logged).toHaveLength(1);
    const body = logged[0]?.body as Record<string, unknown>;
    expect(body).toMatchObject({
      scope: "all", format: "png", nodes: 5, edges: 4,
      filters: { until: null, cross_only: false, show_deleted: false, hidden_nodes: [], hidden_edges: [], view: "3d" },
    });
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new Uint8Array([137, 80, 78, 71])));
    expect(body.sha256).toBe(Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join(""));
    expect(createObjectURL.mock.calls[0]?.[0].type).toBe("image/png");
  } finally {
    URL.createObjectURL = originalCreate;
    URL.revokeObjectURL = originalRevoke;
    click.mockRestore();
  }
});

it("falls back to the flat graph and says why when the browser cannot draw 3D", async () => {
  window.localStorage.setItem(DIMENSION_KEY, "3d");
  const { user } = open({ [`POST ${API}/graph/exports`]: () => respond(500, {}) });
  await user.click(await screen.findByRole("button", { name: "圖譜" }));
  await screen.findByRole("application", { name: "立體知識圖譜" });
  act(() => shown().onFail("這個瀏覽器無法顯示立體圖（不支援 WebGL），請改用平面圖。"));
  expect(screen.getByRole("alert")).toHaveTextContent("不支援 WebGL");
  expect(await screen.findByRole("group", { name: /知識圖譜/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "平面" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("button", { name: "下載 SVG" })).toBeEnabled();
});
