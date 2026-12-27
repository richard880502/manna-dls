import { describe, expect, it } from "vitest";
import {
  dayOf,
  days,
  defaultFilters,
  shown,
  nodeShown,
  lineageDepth,
  NODE_ORDER,
  buildModel,
  type Graph,
  type GraphNode,
  type GraphEdge,
} from "../research/graphModel";

const node = (id: string, kind: GraphNode["kind"], teacher: number | null, created: string, deleted = false): GraphNode => ({ id, kind, label: id, teacher_id: teacher, created_at: created, deleted });
const edge = (source: string, target: string, kind: GraphEdge["kind"], created: string): GraphEdge => ({ source, target, kind, created_at: created });

describe("dayOf", () => {
  it("uses the day in Taipei time", () => {
    expect(dayOf("2026-09-01T15:59:59Z")).toBe("2026-09-01");
    expect(dayOf("2026-09-01T16:00:00Z")).toBe("2026-09-02");
  });
});

describe("days", () => {
  it("lists each Taipei day once, oldest first, from nodes and edges", () => {
    const graph: Graph = {
      nodes: [
        node("a", "worksheet", 1, "2026-09-03T01:00:00Z"),
        node("b", "worksheet", 1, "2026-09-01T01:00:00Z"),
        node("c", "worksheet", 1, "2026-09-03T05:00:00Z"),
      ],
      edges: [edge("a", "b", "remix", "2026-09-02T01:00:00Z")],
    };
    expect(days(graph)).toEqual(["2026-09-01", "2026-09-02", "2026-09-03"]);
  });
});

describe("shown: until", () => {
  const graph: Graph = {
    nodes: [
      node("teacher:1", "teacher", 1, "2026-09-01T00:00:00Z"),
      node("worksheet:2", "worksheet", 1, "2026-09-02T00:00:00Z"),
      node("worksheet:3", "worksheet", 1, "2026-09-05T00:00:00Z"),
    ],
    edges: [
      edge("teacher:1", "worksheet:2", "own", "2026-09-02T00:00:00Z"),
      edge("teacher:1", "worksheet:3", "own", "2026-09-05T00:00:00Z"),
      edge("worksheet:3", "worksheet:2", "remix", "2026-09-05T00:00:00Z"),
    ],
  };
  const model = buildModel(graph);
  const scope = { nodes: model.nodes, edges: model.edges };

  it("hides later points and later edges", () => {
    const result = shown(scope, { ...defaultFilters(), until: "2026-09-04" });
    expect(result.nodes.map((n) => n.id)).toEqual(["teacher:1", "worksheet:2"]);
    expect(result.edges.map((e) => `${e.kind}>${e.target}`)).toEqual(["own>worksheet:2"]);
  });

  it("shows everything when until is null", () => {
    const all = shown(scope, defaultFilters());
    expect(all.nodes.map((n) => n.id)).toEqual(["teacher:1", "worksheet:2", "worksheet:3"]);
    expect(all.edges).toHaveLength(3);
  });

  it("shows nothing before every point", () => {
    const none = shown(scope, { ...defaultFilters(), until: "2026-08-31" });
    expect(none.nodes).toEqual([]);
    expect(none.edges).toEqual([]);
  });

  it("hides an edge made after both of its points", () => {
    const graph2: Graph = {
      nodes: [
        node("teacher:1", "teacher", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:2", "worksheet", 1, "2026-09-02T00:00:00Z"),
      ],
      edges: [
        edge("teacher:1", "worksheet:2", "own", "2026-09-02T00:00:00Z"),
        edge("teacher:1", "worksheet:2", "save", "2026-09-06T00:00:00Z"),
      ],
    };
    const model2 = buildModel(graph2);
    const scope2 = { nodes: model2.nodes, edges: model2.edges };
    expect(shown(scope2, { ...defaultFilters(), until: "2026-09-05" }).edges.map((e) => e.kind)).toEqual(["own"]);
    expect(shown(scope2, defaultFilters()).edges.map((e) => e.kind)).toEqual(["own", "save"]);
  });
});

describe("shown: focus", () => {
  const node2 = node("worksheet:2", "worksheet", 1, "2026-09-02T00:00:00Z", true);
  const node3 = node("worksheet:3", "worksheet", 1, "2026-09-03T00:00:00Z", true);
  const graph: Graph = {
    nodes: [node("teacher:1", "teacher", 1, "2026-09-01T00:00:00Z"), node2, node3],
    edges: [],
  };
  const model = buildModel(graph);
  const scope = { nodes: model.nodes, edges: model.edges };

  it("draws the focus even when deleted, but not other deleted points", () => {
    const withFocus = shown(scope, defaultFilters(), "worksheet:2");
    expect(withFocus.nodes.map((n) => n.id)).toEqual(["teacher:1", "worksheet:2"]);
    const noFocus = shown(scope, defaultFilters());
    expect(noFocus.nodes.map((n) => n.id)).toEqual(["teacher:1"]);
    expect(nodeShown(node2, defaultFilters(), "worksheet:2")).toBe(true);
  });

  it("still obeys the kind filter", () => {
    const noWorksheet = {
      ...defaultFilters(),
      nodeKinds: new Set(NODE_ORDER.filter((kind) => kind !== "worksheet")),
    };
    expect(nodeShown(node2, noWorksheet, "worksheet:2")).toBe(false);
  });

  it("still obeys until", () => {
    expect(nodeShown(node2, { ...defaultFilters(), until: "2026-09-01" }, "worksheet:2")).toBe(false);
  });
});

describe("shown: exportableOnly", () => {
  const graph: Graph = {
    nodes: [
      { ...node("teacher:1", "teacher", 1, "2026-09-01T00:00:00Z"), exportable: true },
      { ...node("teacher:2", "teacher", 2, "2026-09-01T00:00:00Z"), exportable: false },
      { ...node("worksheet:3", "worksheet", 2, "2026-09-01T00:00:00Z"), exportable: false },
      node("material:4", "platform_material", null, "2026-09-01T00:00:00Z"),
    ],
    edges: [
      edge("teacher:2", "worksheet:3", "own", "2026-09-01T00:00:00Z"),
      edge("worksheet:3", "material:4", "use", "2026-09-01T00:00:00Z"),
      edge("teacher:1", "material:4", "save", "2026-09-01T00:00:00Z"),
    ],
  };
  const scope = buildModel(graph);

  it("draws every point until asked", () => {
    expect(shown(scope, defaultFilters()).nodes).toHaveLength(4);
  });

  it("leaves out points that cannot be exported and their edges, the focus too", () => {
    const result = shown(scope, { ...defaultFilters(), exportableOnly: true }, "worksheet:3");
    expect(result.nodes.map((n) => n.id)).toEqual(["teacher:1", "material:4"]);
    expect(result.edges.map((e) => e.kind)).toEqual(["save"]);
  });
});

describe("lineageDepth", () => {
  it("walks remix and compose in both directions from the focus", () => {
    const graph: Graph = {
      nodes: [
        node("worksheet:1", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:2", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:3", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:4", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:5", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:6", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:7", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("material:8", "own_material", 1, "2026-09-01T00:00:00Z"),
      ],
      edges: [
        edge("worksheet:2", "worksheet:1", "remix", "2026-09-01T00:00:00Z"),
        edge("worksheet:3", "worksheet:2", "remix", "2026-09-01T00:00:00Z"),
        edge("worksheet:1", "worksheet:5", "compose", "2026-09-01T00:00:00Z"),
        edge("worksheet:5", "worksheet:6", "compose", "2026-09-01T00:00:00Z"),
        edge("worksheet:4", "worksheet:1", "remix", "2026-09-01T00:00:00Z"),
        edge("worksheet:1", "material:8", "use", "2026-09-01T00:00:00Z"),
        edge("worksheet:7", "worksheet:6", "remix", "2026-09-01T00:00:00Z"),
      ],
    };
    const depth = lineageDepth(buildModel(graph), "worksheet:1");
    expect(Object.fromEntries(depth)).toEqual({
      "worksheet:1": 0,
      "worksheet:2": 1,
      "worksheet:3": 2,
      "worksheet:4": 1,
      "worksheet:5": -1,
      "worksheet:6": -2,
    });
  });

  it("terminates on a cycle", () => {
    const graph: Graph = {
      nodes: [
        node("worksheet:a", "worksheet", 1, "2026-09-01T00:00:00Z"),
        node("worksheet:b", "worksheet", 1, "2026-09-01T00:00:00Z"),
      ],
      edges: [
        edge("worksheet:a", "worksheet:b", "remix", "2026-09-01T00:00:00Z"),
        edge("worksheet:b", "worksheet:a", "remix", "2026-09-01T00:00:00Z"),
      ],
    };
    const depth = lineageDepth(buildModel(graph), "worksheet:a");
    expect(Object.fromEntries(depth)).toEqual({ "worksheet:a": 0, "worksheet:b": -1 });
  });
});
