import type { Graph } from "../../research/graphModel";

const AT = "2026-11-01T00:00:00Z";

export const node = (id: string, kind: Graph["nodes"][number]["kind"], label: string, teacher: number | null, deleted = false, created = AT) =>
  ({ id, kind, label, teacher_id: teacher, created_at: created, deleted });

export const edge = (source: string, target: string, kind: Graph["edges"][number]["kind"], created = AT) =>
  ({ source, target, kind, created_at: created });

/** Two teachers: their worksheets, one of them deleted, a unit, and one remix between them. */
export const GRAPH: Graph = {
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
