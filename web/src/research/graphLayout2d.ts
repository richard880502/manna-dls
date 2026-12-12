import { useCallback, useEffect, useMemo, useState } from "react";
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import type { SimulationLinkDatum, SimulationNodeDatum } from "d3-force";
import { clusterForce, linkDistance, linkStrength, seeded } from "./graphForces";
import { FLOW_COLUMN, NODE_KINDS } from "./graphModel";
import type { EdgeKind, GraphNode, ModelEdge } from "./graphModel";

export type Datum = GraphNode & SimulationNodeDatum;
type Link = SimulationLinkDatum<Datum> & {
  id: string;
  kind: EdgeKind;
  cross: boolean;
  created_at: string;
};

/** overview: teachers on a ring. teacher: the focus teacher in the middle, the teachers whose
 *  work they borrow or lend on the ring. flow: one worksheet's line, left to right. */
type Mode = "overview" | "teacher" | "flow";
export interface Plan {
  mode: Mode;
  focus: string | null;
  /** Remix and compose steps from the focus worksheet (flow only). */
  depth: Map<string, number>;
}

const FAR = { use: 150, aligns: 150, cross: 260 };
const COLUMN_GAP = 300;
const ROW_GAP = 120;
/** Side by side within a row: worksheets the same number of steps away, and the teachers. */
const SLOT_GAP = 160;

/** Columns by kind; worksheets in rows by remix step (sources above, remixes below), the
 *  teachers in a row underneath. Points sharing a row are spread side by side. */
function flowSimulation(nodes: Datum[], links: Link[], depth: Map<string, number>) {
  const rnd = seeded(11);
  const steps = [...depth.values()];
  const bottom = (steps.length ? Math.max(...steps) : 0) * ROW_GAP + 220;
  const rows = new Map<string, Datum[]>();
  for (const node of nodes) {
    const row = node.kind === "teacher" ? "teachers" : node.kind === "worksheet" ? `w${depth.get(node.id) ?? 0}` : null;
    if (row !== null) rows.set(row, [...(rows.get(row) ?? []), node]);
  }
  const slot = new Map<string, number>();
  let widest = 0;
  for (const [row, members] of rows) {
    members.forEach((node, i) => slot.set(node.id, (i - (members.length - 1) / 2) * SLOT_GAP));
    if (row !== "teachers") widest = Math.max(widest, (members.length - 1) * SLOT_GAP);
  }
  // A wide row of remixes pushes the material and activity columns outwards.
  const gap = Math.max(COLUMN_GAP, widest / 2 + 200);
  const x = (node: Datum) => slot.get(node.id) ?? (FLOW_COLUMN[node.kind] ?? 0) * gap;
  const y = (node: Datum) => (node.kind === "teacher" ? bottom
    : node.kind === "worksheet" ? (depth.get(node.id) ?? 0) * ROW_GAP : 0);
  for (const node of nodes) {
    node.x = x(node) + (rnd() - 0.5) * 80;
    node.y = y(node) + (rnd() - 0.5) * 80;
  }
  return forceSimulation<Datum, Link>(nodes)
    .force("link", forceLink<Datum, Link>(links).id((node) => node.id).distance(110).strength(0.08))
    .force("charge", forceManyBody<Datum>().strength(-160).distanceMax(260))
    .force(
      "collide",
      forceCollide<Datum>((node) => NODE_KINDS[node.kind].radius + (node.kind === "teacher" ? 12 : 8)).iterations(2),
    )
    .force("column", forceX<Datum>(x).strength((node) => (node.kind === "teacher" ? 0.3 : 0.6)))
    .force("row", forceY<Datum>(y).strength((node) => (node.kind === "worksheet" || node.kind === "teacher" ? 0.6 : 0.04)));
}

/** Lays the scope out once (300 ticks, nothing animated) on copies of its points. The returned
 *  simulation is only restarted while a point is dragged; its ticks re-render through `rerender`. */
export function useLayout(scope: { nodes: GraphNode[]; edges: ModelEdge[] }, plan: Plan) {
  const [, setTick] = useState(0);
  const rerender = useCallback(() => setTick((n) => n + 1), []);

  const layout = useMemo(() => {
    const nodes: Datum[] = scope.nodes.map((node) => ({ ...node }));
    const links: Link[] = scope.edges.map((edge) => ({
      id: edge.id,
      kind: edge.kind,
      cross: edge.cross,
      created_at: edge.created_at,
      source: edge.source,
      target: edge.target,
    }));
    if (plan.mode === "flow") {
      const sim = flowSimulation(nodes, links, plan.depth);
      sim.stop();
      for (let i = 0; i < 300; i++) sim.tick();
      return { nodes, edges: links, sim };
    }
    const rnd = seeded(11);
    const teachersIn = nodes.filter((node) => node.kind === "teacher");
    const byTeacher = new Map<number, Datum>();
    for (const teacher of teachersIn) {
      if (teacher.teacher_id !== null) byTeacher.set(teacher.teacher_id, teacher);
    }
    const asp = Math.max(1.2, Math.min(2.2, 1000 / 600));
    const rx = 300 * asp;
    const ry = 300;
    const anchor = new Map<string, { x: number; y: number }>();
    const middle = plan.mode === "teacher" ? teachersIn.find((teacher) => teacher.id === plan.focus) : undefined;
    if (middle) {
      anchor.set(middle.id, { x: 0, y: 0 });
      middle.x = 0;
      middle.y = 0;
    }
    const ring = teachersIn.filter((teacher) => teacher !== middle);
    ring.forEach((teacher, i) => {
      const angle = (i * 2 * Math.PI) / Math.max(1, ring.length) - Math.PI / 2;
      const point = { x: rx * Math.cos(angle), y: ry * Math.sin(angle) };
      anchor.set(teacher.id, point);
      teacher.x = point.x;
      teacher.y = point.y;
    });
    for (const node of nodes) {
      if (node.kind === "teacher") continue;
      const owner = node.teacher_id === null ? undefined : byTeacher.get(node.teacher_id);
      node.x = (owner?.x ?? 0) + (rnd() - 0.5) * 140;
      node.y = (owner?.y ?? 0) + (rnd() - 0.5) * 140;
    }
    const anchorStrength = (node: Datum) =>
      anchor.has(node.id) ? 0.25 : (node.teacher_id === null ? 0.012 : 0);
    const sim = forceSimulation<Datum, Link>(nodes)
      .force("link", forceLink<Datum, Link>(links).id((node) => node.id)
        .distance((link) => linkDistance(link, FAR)).strength(linkStrength))
      .force(
        "charge",
        forceManyBody<Datum>()
          .strength((node) => (node.kind === "teacher" ? -360 : -110))
          .distanceMax(260),
      )
      .force(
        "collide",
        forceCollide<Datum>(
          (node) => NODE_KINDS[node.kind].radius + (node.kind === "teacher" ? 12 : 6),
        ).iterations(2),
      )
      .force("cluster", clusterForce(byTeacher, 0.1, ["x", "y"]))
      .force("anchorX", forceX<Datum>((node) => anchor.get(node.id)?.x ?? 0).strength(anchorStrength))
      .force("anchorY", forceY<Datum>((node) => anchor.get(node.id)?.y ?? 0).strength(anchorStrength));
    sim.stop();
    for (let i = 0; i < 300; i++) sim.tick();
    return { nodes, edges: links, sim };
  }, [scope, plan]);

  useEffect(() => {
    const { sim } = layout;
    let raf = 0;
    const onTick = () => {
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        rerender();
      });
    };
    sim.on("tick", onTick);
    sim.on("end", () => { sim.stop(); });
    return () => {
      if (raf) cancelAnimationFrame(raf);
      sim.on("tick", null);
      sim.on("end", null);
      sim.stop();
    };
  }, [layout, rerender]);

  // Stable between renders: the points' positions change in place, not the object.
  return useMemo(() => ({ ...layout, rerender }), [layout, rerender]);
}
