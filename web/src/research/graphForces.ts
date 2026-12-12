import { isBridge } from "./graphModel";
import type { EdgeKind, NodeKind } from "./graphModel";

type Axis = "x" | "y" | "z";
interface Datum {
  kind: NodeKind;
  teacher_id: number | null;
  x?: number;
  y?: number;
  z?: number;
  vx?: number;
  vy?: number;
  vz?: number;
}

interface Link {
  kind: EdgeKind;
  cross: boolean;
  // The simulation resolves ids to nodes before evaluating distance and strength.
  target: string | number | Datum;
}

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

export function linkDistance(link: Link, far: { use: number; aligns: number; cross: number }): number {
  const target = link.target as Datum;
  if (link.kind === "own") return target.kind === "unit" ? 55 : 70;
  if (link.kind === "belong" || link.kind === "plan") return 34;
  if (link.kind === "use") return isBridge(target) ? far.use : 40;
  if (link.kind === "aligns") return far.aligns;
  return link.cross ? far.cross : 50;
}
export function linkStrength(link: Link): number {
  const target = link.target as Datum;
  if (link.kind === "own") return 0.05;
  if (link.kind === "belong" || link.kind === "plan") return 0.5;
  if (link.kind === "use") return isBridge(target) ? 0.02 : 0.4;
  if (link.kind === "aligns") return 0.015;
  return link.cross ? 0.008 : 0.15;
}

/** Pulls each teacher's work towards that teacher. */
export function clusterForce(byTeacher: Map<number, Datum>, k: number, axes: Axis[]) {
  let group: Datum[] = [];
  const force = (alpha: number) => {
    for (const node of group) {
      if (node.kind === "teacher" || node.teacher_id === null) continue;
      const owner = byTeacher.get(node.teacher_id);
      if (!owner) continue;
      for (const axis of axes) {
        const velocity = `v${axis}` as const;
        node[velocity] = (node[velocity] ?? 0) + ((owner[axis] ?? 0) - (node[axis] ?? 0)) * k * alpha;
      }
    }
  };
  return Object.assign(force, { initialize: (nodes: Datum[]) => { group = nodes; } });
}
