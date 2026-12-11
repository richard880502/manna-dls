import { describe, expect, it } from "vitest";
import {
  buildModel, counts, defaultFilters, EDGE_ORDER, keyOf, layoutScope, matches, NODE_KINDS,
  NODE_ORDER, relations, shapePath, shown, teachersUsing,
  type EdgeKind, type Graph, type GraphEdge, type GraphNode, type Model, type NodeKind,
} from "../research/graphModel";

const AT = "2026-11-01T00:00:00Z";

const node = (id: string, kind: NodeKind, label: string, teacher_id: number | null, deleted = false): GraphNode =>
  ({ id, kind, label, teacher_id, created_at: AT, deleted });
const edge = (source: string, target: string, kind: EdgeKind): GraphEdge =>
  ({ source, target, kind, created_at: AT });

const graph: Graph = {
  nodes: [
    node("teacher:1", "teacher", "T-01", 1),
    node("teacher:2", "teacher", "T-02", 2),
    node("unit:10", "unit", "Unit 10", 1),
    node("lesson:11", "lesson", "Lesson 11", 1),
    node("worksheet:20", "worksheet", "Water cycle", 1),
    node("worksheet:21", "worksheet", "Rain", 2),
    node("worksheet:22", "worksheet", "Old", 1, true),
    node("material:30", "own_material", "My text", 1),
    node("material:31", "platform_material", "Map", null),
    node("activity:40", "activity", "Role play", 1),
    node("curriculum:C1", "curriculum", "C1", null),
    node("resource:50", "resource", "Song", 2),
  ],
  edges: [
    edge("teacher:1", "unit:10", "own"),
    edge("teacher:1", "worksheet:20", "own"),
    edge("teacher:2", "worksheet:21", "own"),
    edge("teacher:1", "worksheet:22", "own"),
    edge("teacher:1", "material:30", "own"),
    edge("teacher:1", "activity:40", "own"),
    edge("teacher:2", "resource:50", "own"),
    edge("lesson:11", "unit:10", "belong"),
    edge("worksheet:20", "lesson:11", "belong"),
    edge("worksheet:20", "material:30", "use"),
    edge("worksheet:20", "material:31", "use"),
    edge("worksheet:21", "material:31", "use"),
    edge("activity:40", "worksheet:20", "plan"),
    edge("activity:40", "curriculum:C1", "aligns"),
    edge("worksheet:21", "worksheet:20", "remix"),
    edge("teacher:2", "worksheet:20", "save"),
    edge("teacher:2", "worksheet:20", "sticker"),
    edge("worksheet:20", "resource:50", "use"),
    edge("worksheet:20", "material:999", "use"),
    edge("worksheet:21", "worksheet:20", "remix"),
  ],
};

const model: Model = buildModel(graph);
const byId = (id: string) => model.byId.get(id)!;
const ids = (nodes: GraphNode[]) => nodes.map((n) => n.id);
const edgeIds = (edges: { id: string }[]) => edges.map((e) => e.id);

describe("graphModel", () => {
  it("buildModel drops edges to missing points and duplicates, and fills the indexes", () => {
    expect(model.edges).toHaveLength(18);
    expect(model.edges.some((e) => e.id === "worksheet:20>material:999:use")).toBe(false);
    expect(model.edges.filter((e) => e.id === "worksheet:21>worksheet:20:remix")).toHaveLength(1);
    expect(model.edges[0]?.id).toBe("teacher:1>unit:10:own");
    expect(model.teachers.get(1)).toBe("T-01");
    expect(model.teachers.get(2)).toBe("T-02");
    expect(edgeIds(model.outgoing.get("worksheet:20")!)).toEqual([
      "worksheet:20>lesson:11:belong",
      "worksheet:20>material:30:use",
      "worksheet:20>material:31:use",
      "worksheet:20>resource:50:use",
    ]);
    expect(edgeIds(model.incoming.get("worksheet:20")!)).toEqual([
      "teacher:1>worksheet:20:own",
      "activity:40>worksheet:20:plan",
      "worksheet:21>worksheet:20:remix",
      "teacher:2>worksheet:20:save",
      "teacher:2>worksheet:20:sticker",
    ]);
  });

  it("marks an edge cross only between two different teachers' work", () => {
    const cross = (id: string) => model.edges.find((e) => e.id === id)!.cross;
    expect(cross("worksheet:21>worksheet:20:remix")).toBe(true);
    expect(cross("teacher:2>worksheet:20:save")).toBe(true);
    expect(cross("teacher:2>worksheet:20:sticker")).toBe(true);
    expect(cross("worksheet:20>resource:50:use")).toBe(true);
    expect(model.edges.filter((e) => e.kind === "own").every((e) => !e.cross)).toBe(true);
    expect(cross("worksheet:20>material:31:use")).toBe(false);
  });

  it("counts the distinct teachers whose work uses a point", () => {
    expect(teachersUsing(model, byId("material:31"))).toBe(2);
    expect(teachersUsing(model, byId("material:30"))).toBe(1);
  });

  it("layoutScope returns everything, or only the cross-teacher scope", () => {
    const all = layoutScope(model, false);
    expect(all.nodes).toHaveLength(graph.nodes.length);
    expect(all.edges).toHaveLength(model.edges.length);

    const scope = layoutScope(model, true);
    expect(ids(scope.nodes).sort()).toEqual(
      ["material:31", "resource:50", "teacher:1", "teacher:2", "worksheet:20", "worksheet:21"].sort(),
    );
    expect(edgeIds(scope.edges)).toEqual([
      "worksheet:20>material:31:use",
      "worksheet:21>material:31:use",
      "worksheet:21>worksheet:20:remix",
      "teacher:2>worksheet:20:save",
      "teacher:2>worksheet:20:sticker",
      "worksheet:20>resource:50:use",
      "teacher:1>worksheet:20:own",
      "teacher:2>worksheet:21:own",
    ]);
    const inScope = new Set(ids(scope.nodes));
    for (const id of ["unit:10", "lesson:11", "material:30", "curriculum:C1", "activity:40"]) {
      expect(inScope.has(id)).toBe(false);
    }
  });

  it("shown applies the node and edge filters", () => {
    const scope = layoutScope(model, false);
    const plain = shown(scope, defaultFilters());
    expect(plain.nodes.some((n) => n.id === "worksheet:22")).toBe(false);
    expect(plain.edges.some((e) => e.id === "teacher:1>worksheet:22:own")).toBe(false);

    const withDeleted = shown(scope, { ...defaultFilters(), showDeleted: true });
    expect(withDeleted.nodes.some((n) => n.id === "worksheet:22")).toBe(true);
    expect(withDeleted.edges.some((e) => e.id === "teacher:1>worksheet:22:own")).toBe(true);

    const noWorksheets = shown(scope, {
      ...defaultFilters(),
      nodeKinds: new Set(NODE_ORDER.filter((k) => k !== "worksheet") as NodeKind[]),
    });
    expect(noWorksheets.nodes.some((n) => n.kind === "worksheet")).toBe(false);
    expect(ids(noWorksheets.nodes)).toEqual([
      "teacher:1", "teacher:2", "unit:10", "lesson:11", "material:30", "material:31",
      "activity:40", "curriculum:C1", "resource:50",
    ]);
    expect(edgeIds(noWorksheets.edges)).toEqual([
      "teacher:1>unit:10:own", "teacher:1>material:30:own", "teacher:1>activity:40:own",
      "teacher:2>resource:50:own", "lesson:11>unit:10:belong", "activity:40>curriculum:C1:aligns",
    ]);

    const noOwn = shown(scope, {
      ...defaultFilters(),
      edgeKinds: new Set(EDGE_ORDER.filter((k) => k !== "own") as EdgeKind[]),
    });
    expect(noOwn.nodes).toHaveLength(plain.nodes.length);
    expect(noOwn.edges.every((e) => e.kind !== "own")).toBe(true);
    expect(noOwn.edges).toHaveLength(plain.edges.length - plain.edges.filter((e) => e.kind === "own").length);
  });

  it("matches on title or owner code, case ignored, over the nodes passed in", () => {
    expect([...matches(model, graph.nodes, "water")]).toEqual(["worksheet:20"]);
    expect([...matches(model, graph.nodes, "T-02")].sort()).toEqual(
      ["resource:50", "teacher:2", "worksheet:21"].sort(),
    );
    expect(matches(model, graph.nodes, "  ").size).toBe(0);
    expect([...matches(model, [byId("worksheet:21")], "t-02")]).toEqual(["worksheet:21"]);
  });

  it("groups relations by kind then direction, out before in", () => {
    const groups = relations(byId("worksheet:20"), model.edges, model);
    expect(groups.map((g) => `${g.kind}/${g.direction}/${g.title}`)).toEqual([
      "own/in/屬於",
      "belong/out/屬於",
      "use/out/用了",
      "plan/in/規劃出的活動",
      "remix/in/被改編成",
      "save/in/被收藏",
      "sticker/in/收到貼紙",
    ]);
    expect(groups[0]?.items.map((i) => i.node.id)).toEqual(["teacher:1"]);
    expect(groups[2]?.items.map((i) => i.node.id)).toEqual(["material:30", "material:31", "resource:50"]);
    const remix = groups.find((g) => g.kind === "remix")!;
    expect(remix.items.map((i) => i.node.id)).toEqual(["worksheet:21"]);
    expect(remix.items[0]?.cross).toBe(true);
  });

  it("counts the detail panel lines", () => {
    expect(counts(byId("worksheet:20"), model)).toEqual([
      "被改編 1 次", "被合成 0 次", "被收藏 1 次", "收到貼紙 1 張", "規劃出 1 個課堂活動",
      "對應 0 個課綱條目",
    ]);
    expect(counts(byId("teacher:1"), model)).toEqual([
      "學習單 2 份", "課堂活動 1 個", "作品被其他老師改編或合成 1 次", "作品被收藏 1 次、收到貼紙 1 張",
    ]);
    expect(counts(byId("material:31"), model)).toEqual(["被 2 份學習單或課使用", "使用的老師 2 位"]);
    expect(counts(byId("curriculum:C1"), model)).toEqual(["被 1 個課堂活動、0 份逐步設計的學習單對應", "涉及老師 1 位"]);
    expect(counts(byId("activity:40"), model)).toEqual(["依 1 份學習單規劃", "對應 1 個課綱條目"]);
  });

  it("shapePath closes every kind's shape and keyOf strips the kind", () => {
    for (const kind of NODE_ORDER) {
      const path = shapePath(kind, NODE_KINDS[kind].radius);
      expect(path.startsWith("M")).toBe(true);
      expect(path.endsWith("Z")).toBe(true);
    }
    expect(keyOf("curriculum:A-1:2")).toBe("A-1:2");
  });
});
