// Where the 3D research graph puts its points, and how it colours them. Free of three.js, so it
// runs in tests; only the lazily loaded 3D view imports it, so the 2D page never loads it.
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from "d3-force-3d";
import type { Force, SimulationNode3D } from "d3-force-3d";
import { CROSS_COLOR, EDGE_COLOR, FLOW_COLUMN, NODE_KINDS, isBridge } from "./graphModel";
import type { EdgeKind, GraphNode, ModelEdge, NodeKind } from "./graphModel";

export interface Point3 { x: number; y: number; z: number }

/** overview: teachers over a sphere. teacher: the focus teacher in the middle. flow: one
 *  worksheet's line, left to right. */
export interface Plan3 {
  mode: "overview" | "teacher" | "flow";
  focus: string | null;
  /** Remix and compose steps from the focus worksheet (flow only): sources negative. */
  depth: Map<string, number>;
}

/** The solid standing for each kind's 2D shape (circle, rounded square, square, diamond, triangle,
 *  hexagon, star). */
export type Solid = "sphere" | "box" | "cube" | "octahedron" | "tetrahedron" | "hexprism" | "icosahedron";
export const SOLID: Record<NodeKind, Solid> = {
  teacher: "sphere",
  worksheet: "sphere",
  unit: "box",
  lesson: "cube",
  own_material: "octahedron",
  platform_material: "octahedron",
  activity: "tetrahedron",
  curriculum: "hexprism",
  resource: "icosahedron",
};

const FLOW_COLUMN_GAP = 300;
const FLOW_ROW_GAP = 130;
const FLOW_SLOT_GAP = 150;

type Datum = GraphNode & SimulationNode3D;
interface Link { source: string | Datum; target: string | Datum; kind: EdgeKind; cross: boolean }

/** A seeded random stream, so the same graph always lands the same way. */
export function seeded(seed: number): () => number {
  let a = seed;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** `count` points spread evenly over a sphere (a golden-angle spiral from top to bottom). */
export function fibonacciSphere(count: number, radius: number): Point3[] {
  const golden = Math.PI * (3 - Math.sqrt(5));
  const points: Point3[] = [];
  for (let i = 0; i < count; i++) {
    const y = 1 - ((i + 0.5) * 2) / count;
    const ring = Math.sqrt(Math.max(0, 1 - y * y));
    const angle = golden * i;
    points.push({ x: Math.cos(angle) * ring * radius, y: y * radius, z: Math.sin(angle) * ring * radius });
  }
  return points;
}

/** How far apart the teachers sit: more teachers, a larger sphere. */
export const teacherSphereRadius = (teachers: number): number => 220 + 40 * Math.sqrt(Math.max(1, teachers));

function linkDistance(link: Link): number {
  const target = link.target as Datum;
  if (link.kind === "own") return target.kind === "unit" ? 55 : 70;
  if (link.kind === "belong" || link.kind === "plan") return 34;
  if (link.kind === "use") return isBridge(target) ? 170 : 40;
  if (link.kind === "aligns") return 170;
  return link.cross ? 280 : 50;
}
function linkStrength(link: Link): number {
  const target = link.target as Datum;
  if (link.kind === "own") return 0.05;
  if (link.kind === "belong" || link.kind === "plan") return 0.5;
  if (link.kind === "use") return isBridge(target) ? 0.02 : 0.4;
  if (link.kind === "aligns") return 0.015;
  return link.cross ? 0.008 : 0.15;
}

/** Pulls each teacher's work towards that teacher. */
function clusterForce(byTeacher: Map<number, Datum>, k: number): Force<Datum> {
  let group: Datum[] = [];
  const force = (alpha: number) => {
    for (const node of group) {
      if (node.kind === "teacher" || node.teacher_id === null) continue;
      const owner = byTeacher.get(node.teacher_id);
      if (!owner) continue;
      node.vx = (node.vx ?? 0) + ((owner.x ?? 0) - (node.x ?? 0)) * k * alpha;
      node.vy = (node.vy ?? 0) + ((owner.y ?? 0) - (node.y ?? 0)) * k * alpha;
      node.vz = (node.vz ?? 0) + ((owner.z ?? 0) - (node.z ?? 0)) * k * alpha;
    }
  };
  return Object.assign(force, { initialize: (nodes: Datum[]) => { group = nodes; } });
}

const collideRadius = (node: Datum): number => NODE_KINDS[node.kind].radius + (node.kind === "teacher" ? 12 : 6);

/** Steps to settle: fewer for a large graph, which already takes seconds. */
export const layoutTicks = (points: number): number => (points > 800 ? 200 : 300);

/** A point as the layout moves it. */
export type Placed = GraphNode & SimulationNode3D;

export interface Layout3D {
  /** Each point's live place: the layout moves these objects. */
  placed: Map<string, Placed>;
  /** Runs steps for about `budgetMs` milliseconds; false once the layout has settled. */
  step(budgetMs: number): boolean;
}

/**
 * Starts laying the scope out; `step` moves it on (a large graph takes seconds, so the 3D view
 * steps a little each frame instead of stopping the page).
 *
 * overview and teacher: the teachers spread over a sphere (a teacher graph's own teacher pinned
 * in the middle), each teacher's work gathered around them, and what teachers share (curriculum
 * items, platform material, community resources) drawn towards the middle, so the links between
 * teachers cross the inside of the sphere.
 *
 * flow: the 2D worksheet line with depth: kinds in columns left to right, remix steps in rows
 * (sources above), worksheets on the same step side by side front to back, teachers underneath.
 */
export function startLayout3d(nodes: GraphNode[], edges: ModelEdge[], plan: Plan3, ticks = layoutTicks(nodes.length)): Layout3D {
  const data: Datum[] = nodes.map((node) => ({ ...node }));
  const ids = new Set(data.map((node) => node.id));
  const links: Link[] = edges
    .filter((edge) => ids.has(edge.source) && ids.has(edge.target))
    .map((edge) => ({ source: edge.source, target: edge.target, kind: edge.kind, cross: edge.cross }));
  const rnd = seeded(11);
  const sim = plan.mode === "flow" ? flowSimulation(data, links, plan.depth, rnd) : sphereSimulation(data, links, plan, rnd);
  // Cool down over exactly `ticks` steps (d3's default cools over 300).
  sim.stop().alphaDecay(1 - 0.001 ** (1 / Math.max(1, ticks)));
  let left = ticks;
  return {
    placed: new Map(data.map((node) => [node.id, node])),
    step(budgetMs) {
      const start = performance.now();
      do {
        if (left <= 0) return false;
        sim.tick();
        left -= 1;
      } while (performance.now() - start < budgetMs);
      return left > 0;
    },
  };
}

/** The whole layout at once (`ticks` steps): each point's place. */
export function layout3d(nodes: GraphNode[], edges: ModelEdge[], plan: Plan3, ticks = layoutTicks(nodes.length)): Map<string, Point3> {
  const layout = startLayout3d(nodes, edges, plan, ticks);
  while (layout.step(Infinity));
  return new Map([...layout.placed].map(([id, node]) => [id, { x: node.x ?? 0, y: node.y ?? 0, z: node.z ?? 0 }]));
}

function sphereSimulation(data: Datum[], links: Link[], plan: Plan3, rnd: () => number) {
  const teachers = data.filter((node) => node.kind === "teacher");
  const byTeacher = new Map<number, Datum>();
  for (const teacher of teachers) if (teacher.teacher_id !== null) byTeacher.set(teacher.teacher_id, teacher);
  const middle = plan.mode === "teacher" ? teachers.find((teacher) => teacher.id === plan.focus) : undefined;
  const around = teachers.filter((teacher) => teacher !== middle);
  const anchor = new Map<string, Point3>();
  if (middle) {
    anchor.set(middle.id, { x: 0, y: 0, z: 0 });
    Object.assign(middle, { x: 0, y: 0, z: 0, fx: 0, fy: 0, fz: 0 });
  }
  fibonacciSphere(around.length, teacherSphereRadius(around.length)).forEach((point, i) => {
    const teacher = around[i]!;
    anchor.set(teacher.id, point);
    Object.assign(teacher, point);
  });
  for (const node of data) {
    if (node.kind === "teacher") continue;
    const owner = node.teacher_id === null ? undefined : byTeacher.get(node.teacher_id);
    node.x = (owner?.x ?? 0) + (rnd() - 0.5) * 140;
    node.y = (owner?.y ?? 0) + (rnd() - 0.5) * 140;
    node.z = (owner?.z ?? 0) + (rnd() - 0.5) * 140;
  }
  const anchorStrength = (node: Datum) => (anchor.has(node.id) ? 0.25 : node.teacher_id === null ? 0.012 : 0);
  return forceSimulation<Datum>(data, 3)
    .force("link", forceLink<Datum, Link>(links).id((node) => node.id).distance(linkDistance).strength(linkStrength))
    .force("charge", forceManyBody<Datum>().strength((node) => (node.kind === "teacher" ? -360 : -110)).distanceMax(280))
    .force("collide", forceCollide<Datum>(collideRadius))
    .force("cluster", clusterForce(byTeacher, 0.1))
    .force("anchorX", forceX<Datum>((node) => anchor.get(node.id)?.x ?? 0).strength(anchorStrength))
    .force("anchorY", forceY<Datum>((node) => anchor.get(node.id)?.y ?? 0).strength(anchorStrength))
    .force("anchorZ", forceZ<Datum>((node) => anchor.get(node.id)?.z ?? 0).strength(anchorStrength));
}

function flowSimulation(data: Datum[], links: Link[], depth: Map<string, number>, rnd: () => number) {
  const steps = [...depth.values()];
  const bottom = -((steps.length ? Math.max(...steps) : 0) * FLOW_ROW_GAP + 220);
  const rows = new Map<string, Datum[]>();
  for (const node of data) {
    const row = node.kind === "teacher" ? "teachers" : node.kind === "worksheet" ? `w${depth.get(node.id) ?? 0}` : null;
    if (row !== null) rows.set(row, [...(rows.get(row) ?? []), node]);
  }
  const slot = new Map<string, number>();
  for (const members of rows.values()) {
    members.forEach((node, i) => slot.set(node.id, (i - (members.length - 1) / 2) * FLOW_SLOT_GAP));
  }
  // Teachers spread left to right underneath; worksheets on the same step spread front to back.
  const x = (node: Datum) => (node.kind === "teacher" ? slot.get(node.id) ?? 0 : (FLOW_COLUMN[node.kind] ?? 0) * FLOW_COLUMN_GAP);
  const y = (node: Datum) => (node.kind === "teacher" ? bottom
    : node.kind === "worksheet" ? -(depth.get(node.id) ?? 0) * FLOW_ROW_GAP : 0);
  const z = (node: Datum) => (node.kind === "worksheet" ? slot.get(node.id) ?? 0 : 0);
  for (const node of data) {
    node.x = x(node) + (rnd() - 0.5) * 80;
    node.y = y(node) + (rnd() - 0.5) * 80;
    node.z = z(node) + (rnd() - 0.5) * 80;
  }
  const pinned = (node: Datum) => node.kind === "worksheet" || node.kind === "teacher";
  return forceSimulation<Datum>(data, 3)
    .force("link", forceLink<Datum, Link>(links).id((node) => node.id).distance(110).strength(0.08))
    .force("charge", forceManyBody<Datum>().strength(-160).distanceMax(280))
    .force("collide", forceCollide<Datum>((node) => collideRadius(node) + 2))
    .force("column", forceX<Datum>(x).strength((node) => (node.kind === "teacher" ? 0.3 : 0.6)))
    .force("row", forceY<Datum>(y).strength((node) => (pinned(node) ? 0.6 : 0.04)))
    .force("depth", forceZ<Datum>(z).strength((node) => (node.kind === "worksheet" ? 0.4 : 0.02)));
}

/** The middle of the points and how far the farthest one is from it (at least `min`). */
export function bounds(points: Point3[], min = 60): { center: Point3; radius: number } {
  if (points.length === 0) return { center: { x: 0, y: 0, z: 0 }, radius: min };
  const lo = { x: Infinity, y: Infinity, z: Infinity };
  const hi = { x: -Infinity, y: -Infinity, z: -Infinity };
  for (const p of points) {
    lo.x = Math.min(lo.x, p.x); lo.y = Math.min(lo.y, p.y); lo.z = Math.min(lo.z, p.z);
    hi.x = Math.max(hi.x, p.x); hi.y = Math.max(hi.y, p.y); hi.z = Math.max(hi.z, p.z);
  }
  const center = { x: (lo.x + hi.x) / 2, y: (lo.y + hi.y) / 2, z: (lo.z + hi.z) / 2 };
  let radius = min;
  for (const p of points) radius = Math.max(radius, Math.hypot(p.x - center.x, p.y - center.y, p.z - center.z));
  return { center, radius };
}

/** `#rrggbb` moved `t` (0–1) of the way towards `to`: how the 3D view fades a line. */
export function mix(from: string, to: string, t: number): string {
  const parse = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const a = parse(from);
  const b = parse(to);
  return `#${a.map((v, i) => Math.round(v + ((b[i] ?? v) - v) * t).toString(16).padStart(2, "0")).join("")}`;
}

/** A line's colour: vermilion between teachers, else its kind's. */
export const edgeColor = (edge: { kind: EdgeKind; cross: boolean }): string => (edge.cross ? CROSS_COLOR : EDGE_COLOR[edge.kind]);
