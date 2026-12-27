/** The research dashboard's graph (#366): what GET /api/research/graph returns and the pure
 *  helpers the graph view draws from. No DOM and no d3 here, so it is tested on its own. */

import { dayOf } from "./dashboardModel";

/** The day (YYYY-MM-DD, Taiwan time) a point or edge was made. */
export { dayOf };

export type NodeKind =
  | "teacher" | "unit" | "lesson" | "own_material" | "platform_material"
  | "worksheet" | "activity" | "curriculum" | "resource";
export type EdgeKind =
  | "own" | "belong" | "use" | "plan" | "aligns" | "remix" | "compose" | "save" | "sticker";

/** One point. `id` is `kind:key` (e.g. `worksheet:12`, `curriculum:<item code>`); a material is
 *  `material:<id>` whichever its kind. `teacher_id` is the owner (a resource's sharer), null for
 *  platform materials and curriculum items. */
export interface GraphNode {
  id: string;
  kind: NodeKind;
  label: string;
  teacher_id: number | null;
  created_at: string;
  deleted: boolean;
  /** #710: false when its teacher has not agreed to research use; missing (an older server) means yes. */
  exportable?: boolean;
}
/** From the work that refers to the one referred to; `own`, `save` and `sticker` start at a teacher. */
export interface GraphEdge {
  source: string;
  target: string;
  kind: EdgeKind;
  created_at: string;
}
export interface Graph { nodes: GraphNode[]; edges: GraphEdge[] }

export const NODE_KINDS: Record<NodeKind, { name: string; radius: number }> = {
  teacher: { name: "老師", radius: 22 },
  unit: { name: "單元", radius: 13 },
  lesson: { name: "課", radius: 8 },
  own_material: { name: "教材：自己的", radius: 10 },
  platform_material: { name: "教材：平台", radius: 11 },
  worksheet: { name: "學習單", radius: 7 },
  activity: { name: "課堂活動", radius: 9 },
  curriculum: { name: "課綱條目", radius: 10 },
  resource: { name: "社群資源", radius: 12 },
};
export const NODE_ORDER: NodeKind[] = [
  "teacher", "unit", "lesson", "own_material", "platform_material", "worksheet", "activity",
  "curriculum", "resource",
];

/** `out` reads from the source's side, `in` from the target's (the detail panel's headings). */
export const EDGE_KINDS: Record<EdgeKind, { name: string; out: string; in: string; arrow: boolean }> = {
  own: { name: "擁有", out: "擁有", in: "屬於", arrow: false },
  belong: { name: "屬於這一課／單元", out: "屬於", in: "包含", arrow: true },
  use: { name: "用這篇教材", out: "用了", in: "被這些使用", arrow: true },
  plan: { name: "依學習單規劃活動", out: "依學習單規劃", in: "規劃出的活動", arrow: true },
  aligns: { name: "對應課綱", out: "對應課綱", in: "被這些活動或學習單對應", arrow: true },
  remix: { name: "改編自", out: "改編自", in: "被改編成", arrow: true },
  compose: { name: "合成自", out: "合成自", in: "被合成進", arrow: true },
  save: { name: "收藏", out: "收藏了", in: "被收藏", arrow: true },
  sticker: { name: "貼紙", out: "貼了貼紙", in: "收到貼紙", arrow: true },
};
export const EDGE_ORDER: EdgeKind[] = [
  "own", "belong", "use", "plan", "aligns", "remix", "compose", "save", "sticker",
];
/** Stroke and arrow colours; dashboard.css uses the same values. */
export const EDGE_COLOR: Record<EdgeKind, string> = {
  own: "#9aa3a8", belong: "#4d7ea8", use: "#3f8f74", plan: "#b0618e", aligns: "#6f63a8",
  remix: "#1b2126", compose: "#1b2126", save: "#1b2126", sticker: "#1b2126",
};
export const CROSS_COLOR = "#d55e00";
/** Fill colours (Okabe–Ito based); dashboard.css's `.k-*` rules use the same values. */
export const NODE_COLOR: Record<NodeKind, string> = {
  teacher: "#1b2126", unit: "#0072b2", lesson: "#56b4e9", own_material: "#e69f00",
  platform_material: "#f0e442", worksheet: "#009e73", activity: "#cc79a7", curriculum: "#6f63a8",
  resource: "#a6761d",
};

/** A worksheet line's columns, left to right: what the worksheets use, the worksheets, what they
 *  lead to. Teachers sit in a row underneath. */
export const FLOW_COLUMN: Partial<Record<NodeKind, number>> = {
  unit: -2, lesson: -2, own_material: -1, platform_material: -1, resource: -1,
  worksheet: 0, activity: 1, curriculum: 2,
};

/** Points several teachers can meet at. */
export const isBridge = (node: Pick<GraphNode, "kind">) =>
  node.kind === "platform_material" || node.kind === "curriculum" || node.kind === "resource";

/** The key after `kind:`, e.g. the worksheet's id. */
export const keyOf = (id: string) => id.slice(id.indexOf(":") + 1);

/** An SVG path centred on 0,0: each kind has its own shape as well as its own colour. */
export function shapePath(kind: NodeKind, r: number): string {
  const polygon = (sides: number, radius: number, rotation: number) => {
    const points: string[] = [];
    for (let i = 0; i < sides; i++) {
      const a = rotation + i * 2 * Math.PI / sides;
      points.push(`${(radius * Math.cos(a)).toFixed(1)},${(radius * Math.sin(a)).toFixed(1)}`);
    }
    return `M${points.join("L")}Z`;
  };
  switch (kind) {
    case "teacher": case "worksheet":
      return `M${-r},0a${r},${r} 0 1,0 ${2 * r},0a${r},${r} 0 1,0 ${-2 * r},0Z`;
    case "unit": {
      const h = r * 0.95, c = r * 0.32;
      return `M${-h + c},${-h}H${h - c}a${c},${c} 0 0 1 ${c},${c}V${h - c}a${c},${c} 0 0 1 ${-c},${c}`
        + `H${-h + c}a${c},${c} 0 0 1 ${-c},${-c}V${-h + c}a${c},${c} 0 0 1 ${c},${-c}Z`;
    }
    case "lesson": return `M${-r * 0.8},${-r * 0.8}h${r * 1.6}v${r * 1.6}h${-r * 1.6}Z`;
    case "own_material": case "platform_material": return polygon(4, r * 1.2, -Math.PI / 2);
    case "activity": return polygon(3, r * 1.15, -Math.PI / 2);
    case "curriculum": return polygon(6, r, 0);
    case "resource": {
      const points: string[] = [];
      for (let i = 0; i < 10; i++) {
        const a = -Math.PI / 2 + i * Math.PI / 5, radius = i % 2 ? r * 1.15 * 0.48 : r * 1.15;
        points.push(`${(radius * Math.cos(a)).toFixed(1)},${(radius * Math.sin(a)).toFixed(1)}`);
      }
      return `M${points.join("L")}Z`;
    }
  }
}

export interface ModelEdge extends GraphEdge {
  /** `source>target:kind`, unique. */
  id: string;
  /** Between two different teachers' work (any kind but `own`). */
  cross: boolean;
}
export interface Model {
  nodes: GraphNode[];
  edges: ModelEdge[];
  byId: Map<string, GraphNode>;
  /** A teacher's research code by teacher id. */
  teachers: Map<number, string>;
  outgoing: Map<string, ModelEdge[]>;
  incoming: Map<string, ModelEdge[]>;
}

export function buildModel(graph: Graph): Model {
  const byId = new Map(graph.nodes.map((node) => [node.id, node]));
  const teachers = new Map<number, string>();
  for (const node of graph.nodes) {
    if (node.kind === "teacher" && node.teacher_id !== null) teachers.set(node.teacher_id, node.label);
  }
  const outgoing = new Map<string, ModelEdge[]>(graph.nodes.map((node) => [node.id, []]));
  const incoming = new Map<string, ModelEdge[]>(graph.nodes.map((node) => [node.id, []]));
  const edges: ModelEdge[] = [];
  const seen = new Set<string>();
  for (const edge of graph.edges) {
    const source = byId.get(edge.source), target = byId.get(edge.target);
    const id = `${edge.source}>${edge.target}:${edge.kind}`;
    if (!source || !target || seen.has(id)) continue;
    seen.add(id);
    const cross = edge.kind !== "own" && source.teacher_id !== null && target.teacher_id !== null
      && source.teacher_id !== target.teacher_id;
    const item = { ...edge, id, cross };
    edges.push(item);
    outgoing.get(edge.source)!.push(item);
    incoming.get(edge.target)!.push(item);
  }
  return { nodes: graph.nodes, edges, byId, teachers, outgoing, incoming };
}

/** The research code of the teacher who owns the point, if any. */
export const ownerOf = (model: Model, node: GraphNode) =>
  node.teacher_id === null ? null : model.teachers.get(node.teacher_id) ?? null;

/** How many different teachers' work points at this one through `use` or `aligns`. */
export function teachersUsing(model: Model, node: GraphNode): number {
  const owners = new Set<number>();
  for (const edge of model.incoming.get(node.id) ?? []) {
    if (edge.kind !== "use" && edge.kind !== "aligns") continue;
    const owner = model.byId.get(edge.source)?.teacher_id;
    if (owner !== null && owner !== undefined) owners.add(owner);
  }
  return owners.size;
}

/** The points and edges laid out. All of them, or with `crossOnly`: the edges between two
 *  teachers, the `use`/`aligns` edges into a bridge point at least two teachers use, each
 *  teacher, and the `own` edge from a teacher to every worksheet already drawn. */
export function layoutScope(model: Model, crossOnly: boolean): { nodes: GraphNode[]; edges: ModelEdge[] } {
  if (!crossOnly) return { nodes: model.nodes, edges: model.edges };
  const ids = new Set<string>();
  const edges = model.edges.filter((edge) => {
    const target = model.byId.get(edge.target)!;
    return edge.cross || ((edge.kind === "use" || edge.kind === "aligns") && isBridge(target)
      && teachersUsing(model, target) >= 2);
  });
  for (const edge of edges) { ids.add(edge.source); ids.add(edge.target); }
  for (const node of model.nodes) if (node.kind === "teacher") ids.add(node.id);
  const owned = model.edges.filter((edge) => edge.kind === "own" && ids.has(edge.source) && ids.has(edge.target)
    && model.byId.get(edge.target)!.kind === "worksheet");
  return { nodes: model.nodes.filter((node) => ids.has(node.id)), edges: [...edges, ...owned] };
}

/** Every day on which a point or edge of the graph was made, oldest first: the time slider's stops. */
export function days(graph: Graph): string[] {
  const all = new Set<string>();
  for (const node of graph.nodes) all.add(dayOf(node.created_at));
  for (const edge of graph.edges) all.add(dayOf(edge.created_at));
  return [...all].sort();
}

export interface Filters {
  nodeKinds: ReadonlySet<NodeKind>;
  edgeKinds: ReadonlySet<EdgeKind>;
  /** Deleted worksheets, units, lessons and 課堂活動, withdrawn resources: off by default. */
  showDeleted: boolean;
  /** #710: leaves out every point that may not be in a downloaded picture: off by default. */
  exportableOnly: boolean;
  /** Only what was made on or before this day (YYYY-MM-DD); null draws every day. */
  until: string | null;
}
export const defaultFilters = (): Filters => ({
  nodeKinds: new Set(NODE_ORDER), edgeKinds: new Set(EDGE_ORDER), showDeleted: false, exportableOnly: false,
  until: null,
});

const madeBy = (created: string, until: string | null) => until === null || dayOf(created) <= until;

/** Whether a downloaded picture may show the point (#710). */
export const canExport = (node: GraphNode) => node.exportable !== false;

/** The focus (the teacher or worksheet a scoped graph is about) is drawn even when deleted. */
export const nodeShown = (node: GraphNode, filters: Filters, focus: string | null = null) =>
  filters.nodeKinds.has(node.kind) && (filters.showDeleted || !node.deleted || node.id === focus)
  && (!filters.exportableOnly || canExport(node)) && madeBy(node.created_at, filters.until);

/** Which of the laid-out points and edges are drawn under the filters. An edge needs both ends. */
export function shown(scope: { nodes: GraphNode[]; edges: ModelEdge[] }, filters: Filters, focus: string | null = null) {
  const nodes = scope.nodes.filter((node) => nodeShown(node, filters, focus));
  const ids = new Set(nodes.map((node) => node.id));
  const edges = scope.edges.filter((edge) => filters.edgeKinds.has(edge.kind)
    && ids.has(edge.source) && ids.has(edge.target) && madeBy(edge.created_at, filters.until));
  return { nodes, edges };
}

/** Steps along remix and compose edges from the focus worksheet: its sources are negative (one
 *  step up is -1), the worksheets made from it positive. The focus is 0; others are absent. */
export function lineageDepth(model: Model, focus: string): Map<string, number> {
  const depth = new Map<string, number>([[focus, 0]]);
  for (const up of [true, false]) {
    let frontier = [focus];
    for (let step = 1; frontier.length > 0; step++) {
      const next: string[] = [];
      for (const at of frontier) {
        for (const edge of (up ? model.outgoing : model.incoming).get(at) ?? []) {
          if (edge.kind !== "remix" && edge.kind !== "compose") continue;
          const other = up ? edge.target : edge.source;
          if (depth.has(other)) continue;
          depth.set(other, up ? -step : step);
          next.push(other);
        }
      }
      frontier = next;
    }
  }
  return depth;
}

/** Points whose title or owner's research code contains the query, case ignored. */
export function matches(model: Model, nodes: GraphNode[], query: string): Set<string> {
  const q = query.trim().toLowerCase();
  if (!q) return new Set();
  return new Set(nodes.filter((node) => node.label.toLowerCase().includes(q)
    || (ownerOf(model, node) ?? "").toLowerCase().includes(q)).map((node) => node.id));
}

export interface RelationGroup {
  kind: EdgeKind;
  direction: "out" | "in";
  title: string;
  items: { node: GraphNode; cross: boolean }[];
}
/** The point's drawn edges, grouped by kind (in `EDGE_ORDER`) and direction (out first). */
export function relations(node: GraphNode, edges: ModelEdge[], model: Model): RelationGroup[] {
  const groups: RelationGroup[] = [];
  for (const kind of EDGE_ORDER) {
    for (const direction of ["out", "in"] as const) {
      const items = edges
        .filter((edge) => edge.kind === kind && (direction === "out" ? edge.source : edge.target) === node.id)
        .map((edge) => ({ node: model.byId.get(direction === "out" ? edge.target : edge.source)!, cross: edge.cross }));
      if (items.length) groups.push({ kind, direction, title: EDGE_KINDS[kind][direction], items });
    }
  }
  return groups;
}

/** The detail panel's counts, over the whole graph (not only what the filters draw). */
export function counts(node: GraphNode, model: Model): string[] {
  const into = (kind: EdgeKind) => (model.incoming.get(node.id) ?? []).filter((edge) => edge.kind === kind).length;
  const from = (kind: EdgeKind) => (model.outgoing.get(node.id) ?? []).filter((edge) => edge.kind === kind).length;
  switch (node.kind) {
    case "worksheet":
      return [`被改編 ${into("remix")} 次`, `被合成 ${into("compose")} 次`, `被收藏 ${into("save")} 次`,
        `收到貼紙 ${into("sticker")} 張`, `規劃出 ${into("plan")} 個課堂活動`, `對應 ${from("aligns")} 個課綱條目`];
    case "teacher": {
      const mine = model.nodes.filter((other) => other.teacher_id === node.teacher_id);
      const ids = new Set(mine.map((other) => other.id));
      let borrowed = 0, saved = 0, stickers = 0;
      for (const edge of model.edges) {
        if (!ids.has(edge.target) || !edge.cross) continue;
        if (edge.kind === "remix" || edge.kind === "compose") borrowed++;
        if (edge.kind === "save") saved++;
        if (edge.kind === "sticker") stickers++;
      }
      return [`學習單 ${mine.filter((other) => other.kind === "worksheet").length} 份`,
        `課堂活動 ${mine.filter((other) => other.kind === "activity").length} 個`,
        `作品被其他老師改編或合成 ${borrowed} 次`, `作品被收藏 ${saved} 次、收到貼紙 ${stickers} 張`];
    }
    case "own_material": case "platform_material": case "resource": {
      const lines = [`被 ${into("use")} 份學習單或課使用`, `使用的老師 ${teachersUsing(model, node)} 位`];
      return node.kind === "resource" ? [...lines, `被收藏 ${into("save")} 次`] : lines;
    }
    case "curriculum": {
      const by = (kind: NodeKind) => (model.incoming.get(node.id) ?? [])
        .filter((edge) => edge.kind === "aligns" && model.byId.get(edge.source)?.kind === kind).length;
      return [`被 ${by("activity")} 個課堂活動、${by("worksheet")} 份逐步設計的學習單對應`,
        `涉及老師 ${teachersUsing(model, node)} 位`];
    }
    case "unit": return [`包含 ${into("belong")} 堂課`];
    case "lesson": return [`有 ${into("belong")} 份學習單`, `用了 ${from("use")} 篇教材`];
    case "activity": return [`依 ${from("plan")} 份學習單規劃`, `對應 ${from("aligns")} 個課綱條目`];
  }
}
