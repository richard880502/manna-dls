import { describe, expect, it } from "vitest";
import { CROSS_COLOR, EDGE_COLOR, NODE_ORDER } from "../research/graphModel";
import type { EdgeKind, GraphNode, ModelEdge, NodeKind } from "../research/graphModel";
import {
  bounds,
  edgeColor,
  fibonacciSphere,
  layout3d,
  mix,
  seeded,
  SOLID,
  startLayout3d,
  teacherSphereRadius,
} from "../research/graphLayout3d";
import type { Point3 } from "../research/graphLayout3d";

const node = (id: string, kind: NodeKind, teacher: number | null): GraphNode => ({
  id,
  kind,
  label: id,
  teacher_id: teacher,
  created_at: "2026-09-01T00:00:00Z",
  deleted: false,
});

const edge = (source: string, target: string, kind: EdgeKind, cross = false): ModelEdge => ({
  id: `${source}>${target}:${kind}`,
  source,
  target,
  kind,
  cross,
  created_at: "2026-09-01T00:00:00Z",
});

const at = (m: Map<string, Point3>, id: string): Point3 => {
  const p = m.get(id);
  if (!p) throw new Error(`no point for ${id}`);
  return p;
};

const dist = (a: Point3, b: Point3): number => Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z);
const origin: Point3 = { x: 0, y: 0, z: 0 };

const overviewGraph = (): { nodes: GraphNode[]; edges: ModelEdge[] } => ({
  nodes: [
    node("teacher:1", "teacher", 1),
    node("teacher:2", "teacher", 2),
    node("teacher:3", "teacher", 3),
    node("worksheet:1", "worksheet", 1),
    node("worksheet:2", "worksheet", 1),
    node("worksheet:3", "worksheet", 2),
    node("worksheet:4", "worksheet", 2),
    node("worksheet:5", "worksheet", 3),
    node("worksheet:6", "worksheet", 3),
    node("curriculum:A", "curriculum", null),
  ],
  edges: [
    edge("teacher:1", "worksheet:1", "own"),
    edge("teacher:1", "worksheet:2", "own"),
    edge("teacher:2", "worksheet:3", "own"),
    edge("teacher:2", "worksheet:4", "own"),
    edge("teacher:3", "worksheet:5", "own"),
    edge("teacher:3", "worksheet:6", "own"),
    edge("worksheet:1", "curriculum:A", "aligns"),
    edge("worksheet:3", "curriculum:A", "aligns"),
  ],
});

const overviewPlan = { mode: "overview" as const, focus: null, depth: new Map<string, number>() };
const teacherPlan = { mode: "teacher" as const, focus: "teacher:2", depth: new Map<string, number>() };

describe("fibonacciSphere", () => {
  it("spreads count points on the sphere surface", () => {
    const points = fibonacciSphere(12, 80);
    expect(points).toHaveLength(12);
    for (const p of points) expect(Math.hypot(p.x, p.y, p.z)).toBeCloseTo(80, 6);
  });

  it("returns nothing for a count of zero", () => {
    expect(fibonacciSphere(0, 80)).toEqual([]);
  });

  it("runs from the top down", () => {
    const ys = fibonacciSphere(9, 80).map((p) => p.y);
    for (let i = 1; i < ys.length; i++) expect(ys[i]!).toBeLessThan(ys[i - 1]!);
  });

  it("puts a single point on the equator", () => {
    const only = fibonacciSphere(1, 50)[0]!;
    expect(Math.hypot(only.x, only.y, only.z)).toBeCloseTo(50, 6);
    expect(only.y).toBeCloseTo(0, 6);
  });
});

describe("teacherSphereRadius", () => {
  it("grows with the number of teachers", () => {
    expect(teacherSphereRadius(30)).toBeGreaterThan(teacherSphereRadius(7));
    expect(teacherSphereRadius(7)).toBeGreaterThan(teacherSphereRadius(1));
  });

  it("treats zero teachers like one", () => {
    expect(teacherSphereRadius(0)).toBe(teacherSphereRadius(1));
  });
});

describe("SOLID", () => {
  it("has a solid for every kind", () => {
    for (const kind of NODE_ORDER) expect(SOLID[kind]).toBeDefined();
  });

  it("maps the round kinds to spheres and curriculum to a hexagonal prism", () => {
    expect(SOLID.teacher).toBe("sphere");
    expect(SOLID.worksheet).toBe("sphere");
    expect(SOLID.own_material).toBe(SOLID.platform_material);
    expect(SOLID.curriculum).toBe("hexprism");
  });
});

describe("seeded", () => {
  it("repeats the same sequence for the same seed", () => {
    const a = seeded(42);
    const b = seeded(42);
    expect(Array.from({ length: 5 }, () => a())).toEqual(Array.from({ length: 5 }, () => b()));
  });

  it("stays in [0, 1)", () => {
    const rnd = seeded(7);
    for (const value of Array.from({ length: 200 }, () => rnd())) {
      expect(value).toBeGreaterThanOrEqual(0);
      expect(value).toBeLessThan(1);
    }
  });

  it("differs between seeds", () => {
    expect(seeded(1)()).not.toBe(seeded(2)());
  });
});

describe("layout3d overview", () => {
  const { nodes, edges } = overviewGraph();

  it("places every node and nothing else", () => {
    const placed = layout3d(nodes, edges, overviewPlan);
    expect(placed.size).toBe(nodes.length);
    expect([...placed.keys()].sort()).toEqual(nodes.map((n) => n.id).sort());
  });

  it("keeps every coordinate finite", () => {
    for (const p of layout3d(nodes, edges, overviewPlan).values()) {
      expect(Number.isFinite(p.x)).toBe(true);
      expect(Number.isFinite(p.y)).toBe(true);
      expect(Number.isFinite(p.z)).toBe(true);
    }
  });

  it("is deterministic", () => {
    expect(layout3d(nodes, edges, overviewPlan)).toEqual(layout3d(nodes, edges, overviewPlan));
  });

  it("gathers each worksheet around its own teacher", () => {
    const placed = layout3d(nodes, edges, overviewPlan);
    const teachers = nodes.filter((n) => n.kind === "teacher");
    for (const w of nodes.filter((n) => n.kind === "worksheet")) {
      const own = teachers.find((t) => t.teacher_id === w.teacher_id);
      if (!own) throw new Error(`no teacher for ${w.id}`);
      const mine = dist(at(placed, w.id), at(placed, own.id));
      for (const other of teachers.filter((t) => t !== own)) {
        expect(mine).toBeLessThan(dist(at(placed, w.id), at(placed, other.id)));
      }
    }
  });

  it("pulls a shared curriculum item towards the middle", () => {
    const placed = layout3d(nodes, edges, overviewPlan);
    const teachers = nodes.filter((n) => n.kind === "teacher");
    const average = teachers.reduce((sum, t) => sum + dist(at(placed, t.id), origin), 0) / teachers.length;
    expect(dist(at(placed, "curriculum:A"), origin)).toBeLessThan(average);
  });

  it("ignores edges that lead outside the graph", () => {
    const placed = layout3d(nodes, [...edges, edge("worksheet:1", "worksheet:999", "use")], overviewPlan);
    expect(placed.size).toBe(nodes.length);
    expect([...placed.keys()].sort()).toEqual(nodes.map((n) => n.id).sort());
  });
});

describe("layout3d teacher", () => {
  const { nodes, edges } = overviewGraph();

  it("pins the focus teacher at the origin", () => {
    const placed = layout3d(nodes, edges, teacherPlan);
    expect(at(placed, "teacher:2").x).toBe(0);
    expect(at(placed, "teacher:2").y).toBe(0);
    expect(at(placed, "teacher:2").z).toBe(0);
  });

  it("keeps the other teachers away from the middle", () => {
    const placed = layout3d(nodes, edges, teacherPlan);
    for (const id of ["teacher:1", "teacher:3"]) {
      expect(dist(at(placed, id), origin)).toBeGreaterThanOrEqual(150);
    }
  });
});

describe("layout3d flow", () => {
  const nodes: GraphNode[] = [
    node("worksheet:1", "worksheet", 1),
    node("worksheet:2", "worksheet", 1),
    node("worksheet:0", "worksheet", 1),
    node("material:5", "own_material", 1),
    node("activity:7", "activity", 1),
    node("curriculum:A", "curriculum", null),
    node("teacher:1", "teacher", 1),
  ];
  const edges: ModelEdge[] = [
    edge("worksheet:2", "worksheet:1", "remix"),
    edge("worksheet:1", "worksheet:0", "remix"),
    edge("worksheet:1", "material:5", "use"),
    edge("activity:7", "worksheet:1", "plan"),
    edge("activity:7", "curriculum:A", "aligns"),
    edge("teacher:1", "worksheet:1", "own"),
  ];
  const depth = new Map<string, number>([
    ["worksheet:1", 0],
    ["worksheet:2", 1],
    ["worksheet:0", -1],
  ]);
  const plan = { mode: "flow" as const, focus: "worksheet:1", depth };

  it("lays the kinds out in columns from left to right", () => {
    const placed = layout3d(nodes, edges, plan);
    expect(at(placed, "material:5").x).toBeLessThan(at(placed, "worksheet:1").x);
    expect(at(placed, "worksheet:1").x).toBeLessThan(at(placed, "activity:7").x);
    expect(at(placed, "activity:7").x).toBeLessThan(at(placed, "curriculum:A").x);
  });

  it("puts remix sources above the worksheets they came from", () => {
    const placed = layout3d(nodes, edges, plan);
    expect(at(placed, "worksheet:0").y).toBeGreaterThan(at(placed, "worksheet:1").y);
    expect(at(placed, "worksheet:1").y).toBeGreaterThan(at(placed, "worksheet:2").y);
  });

  it("hangs the teachers underneath the line", () => {
    const placed = layout3d(nodes, edges, plan);
    for (const w of nodes.filter((n) => n.kind === "worksheet")) {
      expect(at(placed, "teacher:1").y).toBeLessThan(at(placed, w.id).y);
    }
  });
});

describe("startLayout3d", () => {
  const { nodes, edges } = overviewGraph();

  it("holds a placed point for every node", () => {
    const layout = startLayout3d(nodes, edges, overviewPlan);
    expect(layout.placed.size).toBe(nodes.length);
    for (const n of nodes) expect(layout.placed.has(n.id)).toBe(true);
  });

  it("reports settled once the ticks are used up", () => {
    const layout = startLayout3d(nodes, edges, overviewPlan);
    expect(layout.step(Infinity)).toBe(false);
    expect(layout.step(0)).toBe(false);
  });

  it("runs one tick per call while ticks remain", () => {
    const layout = startLayout3d(nodes, edges, overviewPlan, 5);
    expect(layout.step(0)).toBe(true);
    expect(layout.step(0)).toBe(true);
    expect(layout.step(0)).toBe(true);
    expect(layout.step(0)).toBe(true);
    expect(layout.step(0)).toBe(false);
  });
});

describe("bounds", () => {
  it("falls back to the origin and the minimum radius for no points", () => {
    const empty = bounds([]);
    expect(empty.center).toEqual({ x: 0, y: 0, z: 0 });
    expect(empty.radius).toBe(60);
  });

  it("centres a symmetric pair and measures its half-width", () => {
    const pair = bounds([{ x: -10, y: 0, z: 0 }, { x: 10, y: 0, z: 0 }], 1);
    expect(pair.center).toEqual({ x: 0, y: 0, z: 0 });
    expect(pair.radius).toBe(10);
  });

  it("never drops below the minimum radius", () => {
    expect(bounds([{ x: 0, y: 0, z: 0 }], 100).radius).toBe(100);
    expect(bounds([{ x: 3, y: 4, z: 0 }]).radius).toBeGreaterThanOrEqual(60);
  });
});

describe("mix", () => {
  it("keeps the start colour at t = 0 and the end colour at t = 1", () => {
    expect(mix("#000000", "#ffffff", 0)).toBe("#000000");
    expect(mix("#000000", "#ffffff", 1)).toBe("#ffffff");
  });

  it("blends halfway", () => {
    expect(mix("#000000", "#ffffff", 0.5)).toBe("#808080");
  });

  it("leaves an identical colour untouched", () => {
    expect(mix("#d55e00", "#d55e00", 0.7)).toBe("#d55e00");
  });
});

describe("edgeColor", () => {
  it("uses the cross colour whatever the kind", () => {
    expect(edgeColor({ kind: "remix", cross: true })).toBe(CROSS_COLOR);
    expect(edgeColor({ kind: "own", cross: true })).toBe(CROSS_COLOR);
  });

  it("uses the kind colour when the edge is not a cross", () => {
    expect(edgeColor({ kind: "remix", cross: false })).toBe(EDGE_COLOR.remix);
  });
});
