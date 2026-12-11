import { Suspense, lazy, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, JSX, PointerEvent as ReactPointerEvent } from "react";
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import type { SimulationLinkDatum, SimulationNodeDatum } from "d3-force";
import {
  CROSS_COLOR,
  EDGE_COLOR,
  EDGE_KINDS,
  EDGE_ORDER,
  FLOW_COLUMN,
  NODE_KINDS,
  NODE_ORDER,
  buildModel,
  counts,
  days,
  defaultFilters,
  isBridge,
  keyOf,
  layoutScope,
  lineageDepth,
  matches,
  ownerOf,
  relations,
  shapePath,
  shown,
} from "./graphModel";
import type { EdgeKind, Filters, Graph, GraphNode, ModelEdge, NodeKind } from "./graphModel";
import type { Graph3DHandle } from "./Graph3D";

/** three.js is large: the 3D view loads the first time the PI turns the graph to 3D. */
const Graph3D = lazy(() => import("./Graph3D"));
type Dimension = "2d" | "3d";
/** The PI's last choice of 2D or 3D, kept in this browser. */
const DIMENSION_KEY = "manna.research.graphDimension";
function savedDimension(): Dimension {
  try {
    return window.localStorage.getItem(DIMENSION_KEY) === "3d" ? "3d" : "2d";
  } catch {
    return "2d";
  }
}

type Datum = GraphNode & SimulationNodeDatum;
type Link = SimulationLinkDatum<Datum> & {
  id: string;
  kind: EdgeKind;
  cross: boolean;
  created_at: string;
};
interface DragState {
  node: Datum;
  startX: number;
  startY: number;
  moved: boolean;
}
/** overview: teachers on a ring. teacher: the focus teacher in the middle, the teachers whose
 *  work they borrow or lend on the ring. flow: one worksheet's line, left to right. */
type Mode = "overview" | "teacher" | "flow";
interface Plan {
  mode: Mode;
  focus: string | null;
  /** Remix and compose steps from the focus worksheet (flow only). */
  depth: Map<string, number>;
}
/** A teacher, as the dashboard opens one. */
export interface TeacherRef { id: number; research_id: string }
/** A worksheet point, as the dashboard opens one; `teacher` is its owner. */
export interface WorksheetRef { id: number; title: string; teacher: TeacherRef | null }
/** A downloaded picture of the graph and what it shows, for the export log (#366, part 3). */
export interface GraphPicture {
  format: "svg" | "png";
  bytes: Uint8Array<ArrayBuffer>;
  nodes: number;
  edges: number;
  filters: {
    until: string | null;
    cross_only: boolean;
    show_deleted: boolean;
    hidden_nodes: NodeKind[];
    hidden_edges: EdgeKind[];
    /** Present when the picture is of the 3D view (PNG only). */
    view?: "3d";
  };
}

/** The page's colours the graph's styles refer to, copied into a downloaded SVG. */
const CSS_VARIABLES = ["--g-paper", "--g-ink", "--g-ink-2", "--g-faint", "--g-hair", "--g-accent", "--g-mono", "--cross"];

/** The graph as a standalone SVG file: every drawn point in view at scale 1, the graph's own
 *  style rules and colours inlined, no hover or search dimming, on a white background. */
function pictureSvg(svg: SVGSVGElement, nodes: Datum[]): { text: string; width: number; height: number } {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const node of nodes) {
    const r = NODE_KINDS[node.kind].radius * 1.3 + 4;
    x0 = Math.min(x0, (node.x ?? 0) - r - 60);
    x1 = Math.max(x1, (node.x ?? 0) + r + 60);
    y0 = Math.min(y0, (node.y ?? 0) - r - (node.kind === "teacher" ? 24 : 0));
    y1 = Math.max(y1, (node.y ?? 0) + r + 16);
  }
  const pad = 24;
  const [x, y] = [Math.floor(x0 - pad), Math.floor(y0 - pad)];
  const [width, height] = [Math.ceil(x1 - x0 + 2 * pad), Math.ceil(y1 - y0 + 2 * pad)];
  const ns = "http://www.w3.org/2000/svg";
  const clone = svg.cloneNode(true) as SVGSVGElement;
  clone.setAttribute("xmlns", ns);
  clone.setAttribute("viewBox", `${x} ${y} ${width} ${height}`);
  clone.setAttribute("width", String(width));
  clone.setAttribute("height", String(height));
  clone.setAttribute("class", "graph-svg");
  for (const name of ["style", "role", "aria-label"]) clone.removeAttribute(name);
  for (const el of clone.querySelectorAll("[tabindex]")) {
    for (const name of ["tabindex", "role", "aria-label", "aria-pressed"]) el.removeAttribute(name);
  }
  // What the PI pointed at or searched for is not part of the picture.
  for (const el of clone.querySelectorAll(".hl, .sel, .match")) el.classList.remove("hl", "sel", "match");
  clone.querySelector(":scope > g")?.removeAttribute("transform");
  const live = getComputedStyle(svg);
  const variables = CSS_VARIABLES.map((name) => `${name}: ${live.getPropertyValue(name).trim() || "#202424"};`).join(" ");
  const rules: string[] = [`svg { --k: 1; ${variables} font-family: ${live.fontFamily || "sans-serif"}; }`];
  for (const sheet of Array.from(document.styleSheets)) {
    let list: CSSRuleList;
    try {
      list = sheet.cssRules;
    } catch {
      continue;
    }
    for (const rule of Array.from(list)) {
      if (rule instanceof CSSStyleRule && /\.(graph-(svg|edge|node|shape|label|tlabel|ring)|[ke]-)/.test(rule.selectorText)) {
        rules.push(rule.cssText);
      }
    }
  }
  const title = document.createElementNS(ns, "title");
  title.textContent = "知識圖譜";
  const style = document.createElementNS(ns, "style");
  style.textContent = rules.join("\n");
  const background = document.createElementNS(ns, "rect");
  for (const [name, value] of [["x", x], ["y", y], ["width", width], ["height", height]] as const) {
    background.setAttribute(name, String(value));
  }
  background.setAttribute("fill", "#ffffff");
  clone.prepend(title, style, background);
  return { text: new XMLSerializer().serializeToString(clone), width, height };
}

/** The SVG drawn onto a canvas at twice its size (at most 8,000 px a side), as PNG bytes. */
async function pictureToPng(text: string, width: number, height: number): Promise<Uint8Array<ArrayBuffer>> {
  const url = URL.createObjectURL(new Blob([text], { type: "image/svg+xml" }));
  try {
    const image = new Image();
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(new Error("無法把圖轉成 PNG。"));
      image.src = url;
    });
    const scale = Math.min(2, 8000 / Math.max(width, height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const context = canvas.getContext("2d");
    if (!context) throw new Error("無法把圖轉成 PNG。");
    context.scale(scale, scale);
    context.drawImage(image, 0, 0, width, height);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("無法把圖轉成 PNG。");
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    URL.revokeObjectURL(url);
  }
}

const COLUMN_GAP = 300;
const ROW_GAP = 120;
/** Side by side within a row: worksheets the same number of steps away, and the teachers. */
const SLOT_GAP = 160;

interface PanState {
  pointerId: number;
  startX: number;
  startY: number;
  tx: number;
  ty: number;
  moved: boolean;
}

const DATE_FORMAT = new Intl.DateTimeFormat("sv-SE", { timeZone: "Asia/Taipei" });
const formatDate = (created: string): string => DATE_FORMAT.format(new Date(created));
const truncate = (label: string): string => (label.length > 18 ? `${label.slice(0, 17)}…` : label);

function mulberry32(seed: number): () => number {
  let a = seed;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function linkDist(link: Link): number {
  const target = link.target as Datum;
  if (link.kind === "own") return target.kind === "unit" ? 55 : 70;
  if (link.kind === "belong" || link.kind === "plan") return 34;
  if (link.kind === "use") return isBridge(target) ? 150 : 40;
  if (link.kind === "aligns") return 150;
  return link.cross ? 260 : 50;
}
function linkStr(link: Link): number {
  const target = link.target as Datum;
  if (link.kind === "own") return 0.05;
  if (link.kind === "belong" || link.kind === "plan") return 0.5;
  if (link.kind === "use") return isBridge(target) ? 0.02 : 0.4;
  if (link.kind === "aligns") return 0.015;
  return link.cross ? 0.008 : 0.15;
}

function clusterForce(byTeacher: Map<number, Datum>, k: number) {
  let group: Datum[] = [];
  const force = (alpha: number) => {
    for (const node of group) {
      if (node.kind === "teacher" || node.teacher_id === null) continue;
      const owner = byTeacher.get(node.teacher_id);
      if (!owner) continue;
      node.vx = (node.vx ?? 0) + ((owner.x ?? 0) - (node.x ?? 0)) * k * alpha;
      node.vy = (node.vy ?? 0) + ((owner.y ?? 0) - (node.y ?? 0)) * k * alpha;
    }
  };
  Object.assign(force, { initialize: (nodes: Datum[]) => { group = nodes; } });
  return force;
}

function pathFor(source: Datum, target: Datum, kind: EdgeKind): string {
  const sx = source.x ?? 0;
  const sy = source.y ?? 0;
  const tx = target.x ?? 0;
  const ty = target.y ?? 0;
  const dx = tx - sx;
  const dy = ty - sy;
  const len = Math.sqrt(dx * dx + dy * dy) || 1;
  const r = EDGE_KINDS[kind].arrow ? NODE_KINDS[target.kind].radius + 2 : 0;
  return `M${sx},${sy}L${tx - (dx / len) * r},${ty - (dy / len) * r}`;
}

function NodeSwatch({ kind }: { kind: NodeKind }) {
  return (
    <svg width={20} height={20} viewBox="-12 -12 24 24" aria-hidden="true">
      <path
        className={`graph-swatch k-${kind}`}
        d={shapePath(kind, kind === "teacher" ? 10 : Math.min(NODE_KINDS[kind].radius, 9))}
      />
    </svg>
  );
}

function EdgeSwatch({ kind }: { kind: EdgeKind }) {
  const arrow = EDGE_KINDS[kind].arrow;
  return (
    <svg width={36} height={12} viewBox="0 0 36 12" aria-hidden="true">
      <line className={`graph-edge e-${kind}`} x1={2} y1={6} x2={arrow ? 25 : 34} y2={6} />
      {arrow ? <path d="M25,2 L33,6 L25,10 Z" fill={EDGE_COLOR[kind]} /> : null}
    </svg>
  );
}

/** Columns by kind; worksheets in rows by remix step (sources above, remixes below), the
 *  teachers in a row underneath. Points sharing a row are spread side by side. */
function flowSimulation(nodes: Datum[], links: Link[], depth: Map<string, number>) {
  const rnd = mulberry32(11);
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
function useLayout(scope: { nodes: GraphNode[]; edges: ModelEdge[] }, plan: Plan) {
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
    const rnd = mulberry32(11);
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
      .force("link", forceLink<Datum, Link>(links).id((node) => node.id).distance(linkDist).strength(linkStr))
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
      .force("cluster", clusterForce(byTeacher, 0.1))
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

export function GraphView({ graph, focus = null, onOpenTeacher, onOpenWorksheet, onDownload }: {
  graph: Graph;
  /** The point a scoped graph is about (`teacher:<id>` or `worksheet:<id>`): drawn in the
   *  middle, selected at first, and drawn even when deleted. */
  focus?: string | null;
  /** The PI clicked 「看這位老師」 on a teacher point. */
  onOpenTeacher: (teacher: TeacherRef) => void;
  /** The PI clicked a worksheet point's 「看脈絡圖」 (graph) or 「看製作歷程」 (list). */
  onOpenWorksheet: (worksheet: WorksheetRef, view: "graph" | "list") => void;
  /** Logs and saves a picture of what is drawn; a rejection's message is shown. */
  onDownload?: (picture: GraphPicture) => Promise<void>;
}): JSX.Element {
  const [filters, setFilters] = useState<Filters>(() => defaultFilters());
  const [crossOnly, setCrossOnly] = useState(false);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<string | null>(focus);
  /** The time slider's stop; null follows the latest day. */
  const [stop, setStop] = useState<number | null>(null);
  const [downloading, setDownloading] = useState(false);
  const [downloadError, setDownloadError] = useState("");
  const [hovered, setHovered] = useState<string | null>(null);
  const [transform, setTransform] = useState({ x: 0, y: 0, k: 1 });
  const [tip, setTip] = useState<{ node: GraphNode; x: number; y: number } | null>(null);
  const tipNode = tip?.node ?? null;
  const [dimension, setDimension] = useState<Dimension>(savedDimension);
  const [autoRotate, setAutoRotate] = useState(false);
  const [settling, setSettling] = useState(false);
  const [noWebgl, setNoWebgl] = useState("");
  const view3dRef = useRef<Graph3DHandle | null>(null);
  const in3d = dimension === "3d" && noWebgl === "";
  const [reducedMotion] = useState(() => (
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false
  ));

  const model = useMemo(() => buildModel(graph), [graph]);
  const scope = useMemo(() => layoutScope(model, crossOnly), [model, crossOnly]);
  const plan = useMemo<Plan>(() => {
    const flow = focus?.startsWith("worksheet:") ?? false;
    return {
      mode: flow ? "flow" : focus?.startsWith("teacher:") ? "teacher" : "overview",
      focus,
      depth: flow && focus ? lineageDepth(model, focus) : new Map(),
    };
  }, [model, focus]);
  const layout = useLayout(scope, plan);
  const { sim, rerender } = layout;
  const posById = useMemo(() => new Map(layout.nodes.map((node) => [node.id, node])), [layout]);
  const stops = useMemo(() => days(graph), [graph]);
  const lastStop = stops.length - 1;
  const stopAt = stop === null ? lastStop : Math.min(stop, lastStop);
  const until = stopAt >= lastStop ? null : stops[stopAt] ?? null;
  const visible = useMemo(() => shown(scope, { ...filters, until }, focus), [scope, filters, until, focus]);
  const drawn = useMemo(() => {
    const nodes: Datum[] = [];
    for (const node of visible.nodes) nodes.push(posById.get(node.id) ?? { ...node, x: 0, y: 0 });
    // The DOM order is the Tab order: kind by kind, then each teacher's work together.
    nodes.sort((a, b) => NODE_ORDER.indexOf(a.kind) - NODE_ORDER.indexOf(b.kind)
      || (a.teacher_id ?? 0) - (b.teacher_id ?? 0) || a.label.localeCompare(b.label, "zh-Hant"));
    return { nodes, edges: visible.edges };
  }, [visible, posById]);
  const matchSet = useMemo(() => matches(model, drawn.nodes, query), [model, drawn, query]);
  const drawnIds = useMemo(() => new Set(drawn.nodes.map((node) => node.id)), [drawn]);
  // A point the filters hid is neither active nor selected (its detail closes).
  const active = (hovered !== null && drawnIds.has(hovered) ? hovered : null)
    ?? (selected !== null && drawnIds.has(selected) ? selected : null);
  const hlSet = useMemo(() => {
    const set = new Set<string>();
    if (!active) return set;
    set.add(active);
    for (const edge of drawn.edges) {
      if (edge.source === active) set.add(edge.target);
      else if (edge.target === active) set.add(edge.source);
    }
    return set;
  }, [active, drawn]);
  const sel = useMemo(
    () => (selected === null ? null : drawn.nodes.find((node) => node.id === selected) ?? null),
    [selected, drawn],
  );
  const groups = useMemo(
    () => (sel === null ? [] : relations(sel, drawn.edges, model)),
    [sel, drawn, model],
  );

  const svgRef = useRef<SVGSVGElement | null>(null);
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const tipRef = useRef<HTMLDivElement | null>(null);
  const panRef = useRef<PanState | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const suppressClick = useRef(false);
  const transformRef = useRef(transform);
  useEffect(() => { transformRef.current = transform; }, [transform]);

  const hasContent = drawn.nodes.length > 0;

  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const onWheel = (ev: WheelEvent) => {
      ev.preventDefault();
      const rect = el.getBoundingClientRect();
      const px = ev.clientX - rect.left;
      const py = ev.clientY - rect.top;
      setTransform((t) => {
        const k = Math.max(0.25, Math.min(6, t.k * Math.exp(-ev.deltaY * 0.002)));
        return { k, x: px - (px - t.x) * (k / t.k), y: py - (py - t.y) * (k / t.k) };
      });
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [hasContent]);

  const fit = useCallback((nodes: Datum[]) => {
    const el = svgRef.current;
    if (!el || nodes.length === 0) return;
    const w = el.clientWidth;
    const h = el.clientHeight;
    if (w < 10 || h < 10) return;
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    for (const node of nodes) {
      const r = NODE_KINDS[node.kind].radius + 6;
      const top = node.kind === "teacher" ? 26 : 0;
      x0 = Math.min(x0, (node.x ?? 0) - r);
      x1 = Math.max(x1, (node.x ?? 0) + r);
      y0 = Math.min(y0, (node.y ?? 0) - r - top);
      y1 = Math.max(y1, (node.y ?? 0) + r);
    }
    const k = Math.min((w - 80) / Math.max(1, x1 - x0), (h - 80) / Math.max(1, y1 - y0), 1.6);
    setTransform({ k, x: w / 2 - (k * (x0 + x1)) / 2, y: h / 2 - (k * (y0 + y1)) / 2 });
  }, []);

  const centerOn = useCallback((node: { x?: number; y?: number }) => {
    const el = svgRef.current;
    if (!el) return;
    const w = el.clientWidth;
    const h = el.clientHeight;
    if (w < 10 || h < 10) return;
    setTransform((t) => ({ k: t.k, x: w / 2 - t.k * (node.x ?? 0), y: h / 2 - t.k * (node.y ?? 0) }));
  }, []);

  // Fit once per layout: filters and the time slider then leave the view where it is.
  useEffect(() => {
    fit(layout.nodes);
  }, [layout, hasContent, fit]);

  const showTip = useCallback((node: GraphNode, clientX: number, clientY: number) => {
    const wrap = canvasRef.current;
    if (!wrap) return;
    const rect = wrap.getBoundingClientRect();
    setTip({ node, x: clientX - rect.left + 14, y: clientY - rect.top + 14 });
  }, []);
  const hideTip = useCallback(() => setTip(null), []);

  useLayoutEffect(() => {
    const el = tipRef.current;
    const wrap = canvasRef.current;
    if (!el || !wrap || !tip) return;
    const bounds = wrap.getBoundingClientRect();
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    let x = tip.x;
    let y = tip.y;
    if (x + w > bounds.width - 4) x = Math.max(4, x - w - 28);
    if (y + h > bounds.height - 4) y = Math.max(4, y - h - 28);
    el.style.left = `${x}px`;
    el.style.top = `${y}px`;
  }, [tip]);

  const selectNode = useCallback((node: GraphNode) => setSelected(node.id), []);

  const moveNode = (drag: DragState, clientX: number, clientY: number) => {
    const el = svgRef.current;
    if (!el) return;
    if (!drag.moved) {
      // Under 3px it is still a click: nothing moves and the layout stays still.
      if (Math.abs(clientX - drag.startX) + Math.abs(clientY - drag.startY) < 3) return;
      drag.moved = true;
      if (!reducedMotion) sim.alphaTarget(0.3).restart();
    }
    const rect = el.getBoundingClientRect();
    const t = transformRef.current;
    const x = (clientX - rect.left - t.x) / t.k;
    const y = (clientY - rect.top - t.y) / t.k;
    drag.node.x = x;
    drag.node.y = y;
    if (!reducedMotion) {
      drag.node.fx = x;
      drag.node.fy = y;
    } else {
      rerender();
    }
  };

  const endNodeDrag = (drag: DragState) => {
    if (!reducedMotion && drag.moved) {
      sim.alphaTarget(0);
      drag.node.fx = null;
      drag.node.fy = null;
    }
    suppressClick.current = drag.moved;
    if (!drag.moved) setSelected(drag.node.id);
  };

  const onNodePointerDown = (ev: ReactPointerEvent<SVGGElement>, node: Datum) => {
    ev.stopPropagation();
    if (ev.pointerType === "mouse" && ev.button !== 0) return;
    suppressClick.current = false;
    hideTip();
    const drag: DragState = { node, startX: ev.clientX, startY: ev.clientY, moved: false };
    dragRef.current = drag;
    const move = (e: PointerEvent) => {
      if (dragRef.current === drag) moveNode(drag, e.clientX, e.clientY);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (dragRef.current !== drag) return;
      dragRef.current = null;
      endNodeDrag(drag);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  };

  const onSvgPointerDown = (ev: ReactPointerEvent<SVGSVGElement>) => {
    if (dragRef.current) return;
    if (ev.pointerType === "mouse" && ev.button !== 0) return;
    const el = svgRef.current;
    if (!el) return;
    panRef.current = {
      pointerId: ev.pointerId,
      startX: ev.clientX,
      startY: ev.clientY,
      tx: transform.x,
      ty: transform.y,
      moved: false,
    };
    el.setPointerCapture(ev.pointerId);
  };

  const onSvgPointerMove = (ev: ReactPointerEvent<SVGSVGElement>) => {
    const pan = panRef.current;
    if (!pan || pan.pointerId !== ev.pointerId) return;
    const dx = ev.clientX - pan.startX;
    const dy = ev.clientY - pan.startY;
    if (Math.abs(dx) > 2 || Math.abs(dy) > 2) pan.moved = true;
    setTransform((t) => ({ ...t, x: pan.tx + dx, y: pan.ty + dy }));
  };

  const onSvgPointerUp = (ev: ReactPointerEvent<SVGSVGElement>) => {
    const pan = panRef.current;
    if (!pan || pan.pointerId !== ev.pointerId) return;
    panRef.current = null;
    const el = svgRef.current;
    if (el && el.hasPointerCapture(ev.pointerId)) el.releasePointerCapture(ev.pointerId);
    if (!pan.moved) {
      setSelected(null);
      setHovered(null);
      hideTip();
    }
  };

  const toggleNodeKind = (kind: NodeKind, on: boolean) => {
    setFilters((f) => {
      const nodeKinds = new Set(f.nodeKinds);
      if (on) nodeKinds.add(kind);
      else nodeKinds.delete(kind);
      return { ...f, nodeKinds };
    });
  };
  const toggleEdgeKind = (kind: EdgeKind, on: boolean) => {
    setFilters((f) => {
      const edgeKinds = new Set(f.edgeKinds);
      if (on) edgeKinds.add(kind);
      else edgeKinds.delete(kind);
      return { ...f, edgeKinds };
    });
  };

  const focusNode = focus === null ? undefined : model.byId.get(focus);
  const plateName = focusNode === undefined ? "全覽"
    : focusNode.kind === "teacher" ? `老師 ${focusNode.label}` : `學習單脈絡 · ${focusNode.label || "未命名"}`;
  const statusText = query.trim() === ""
    ? ""
    : (matchSet.size > 0 ? `找到 ${matchSet.size} 個` : "沒有符合的點");
  const svgClass = `graph-svg${active ? " hovering" : ""}${matchSet.size > 0 ? " searching" : ""}${crossOnly ? " crossonly" : ""}`;
  const chooseDimension = (next: Dimension) => {
    setDimension(next);
    setNoWebgl("");
    setHovered(null);
    hideTip();
    try {
      window.localStorage.setItem(DIMENSION_KEY, next);
    } catch {
      // Private browsing: the choice lasts until the page is left.
    }
  };
  const download = async (format: GraphPicture["format"]) => {
    const svg = svgRef.current;
    const view3d = view3dRef.current;
    if (!onDownload || (in3d ? !view3d || format !== "png" : !svg)) return;
    setDownloading(true);
    setDownloadError("");
    try {
      let bytes: Uint8Array<ArrayBuffer>;
      if (in3d && view3d) {
        bytes = await view3d.snapshot();
      } else {
        const picture = pictureSvg(svg!, drawn.nodes);
        bytes = format === "svg" ? new TextEncoder().encode(picture.text)
          : await pictureToPng(picture.text, picture.width, picture.height);
      }
      await onDownload({
        format,
        bytes,
        nodes: drawn.nodes.length,
        edges: drawn.edges.length,
        filters: {
          until,
          cross_only: crossOnly,
          show_deleted: filters.showDeleted,
          hidden_nodes: NODE_ORDER.filter((kind) => !filters.nodeKinds.has(kind)),
          hidden_edges: EDGE_ORDER.filter((kind) => !filters.edgeKinds.has(kind)),
          ...(in3d ? { view: "3d" as const } : {}),
        },
      });
    } catch (error) {
      setDownloadError(error instanceof Error && error.message ? error.message : "下載失敗，請再試一次。");
    } finally {
      setDownloading(false);
    }
  };
  const openWorksheet = (node: GraphNode, view: "graph" | "list") => () => onOpenWorksheet({
    id: Number(keyOf(node.id)),
    title: node.label,
    teacher: node.teacher_id === null ? null : { id: node.teacher_id, research_id: ownerOf(model, node) ?? "" },
  }, view);

  const tipBox = (
    <div className="graph-tip" role="tooltip" ref={tipRef} hidden={tipNode === null}>
      {tipNode ? (
        <>
          <b>{NODE_KINDS[tipNode.kind].name}</b>　{tipNode.label}
          <br />
          {tipNode.kind === "teacher" ? "" : ownerOf(model, tipNode) ? `老師 ${ownerOf(model, tipNode)} · ` : "平台／公共 · "}
          建立 {formatDate(tipNode.created_at)}
        </>
      ) : null}
    </div>
  );

  return (
    <div className="graph-view">
      <div className="graph-main">
        <div className="graph-controls">
          <div className="graph-tool">
          <span className="graph-tool-label" aria-hidden="true">檢索 <i>Query</i></span>
          <label>
            搜尋{" "}
            <input
              type="search"
              value={query}
              placeholder="標題或研究代號"
              autoComplete="off"
              onChange={(ev) => setQuery(ev.target.value)}
            />
          </label>
          <span className="graph-status" role="status">{statusText}</span>
          </div>
          <div className="graph-tool">
          <span className="graph-tool-label" aria-hidden="true">篩選 <i>Filter</i></span>
          <label>
            <input
              type="checkbox"
              checked={crossOnly}
              onChange={(ev) => {
                setCrossOnly(ev.target.checked);
                setSelected(null);
                setHovered(null);
              }}
            />
            只看跨老師的關係
          </label>
          <label>
            <input
              type="checkbox"
              checked={filters.showDeleted}
              onChange={(ev) => setFilters((f) => ({ ...f, showDeleted: ev.target.checked }))}
            />
            顯示已刪除的
          </label>
          <details className="graph-filters">
            <summary>顯示哪些種類</summary>
            <div className="graph-filter-pop">
              <fieldset>
                <legend>點</legend>
                {NODE_ORDER.map((kind) => (
                  <label key={kind} htmlFor={`graph-node-${kind}`}>
                    <input
                      id={`graph-node-${kind}`}
                      type="checkbox"
                      checked={filters.nodeKinds.has(kind)}
                      onChange={(ev) => toggleNodeKind(kind, ev.target.checked)}
                    />
                    <NodeSwatch kind={kind} />
                    {NODE_KINDS[kind].name}
                  </label>
                ))}
              </fieldset>
              <fieldset>
                <legend>線</legend>
                {EDGE_ORDER.map((kind) => (
                  <label key={kind} htmlFor={`graph-edge-${kind}`}>
                    <input
                      id={`graph-edge-${kind}`}
                      type="checkbox"
                      checked={filters.edgeKinds.has(kind)}
                      onChange={(ev) => toggleEdgeKind(kind, ev.target.checked)}
                    />
                    <EdgeSwatch kind={kind} />
                    {EDGE_KINDS[kind].name}
                  </label>
                ))}
              </fieldset>
            </div>
          </details>
          </div>
          <div className="graph-tool">
          <span className="graph-tool-label" aria-hidden="true">視圖 <i>View</i></span>
          <span className="graph-dims" role="group" aria-label="平面或立體">
            <button type="button" aria-pressed={!in3d} onClick={() => chooseDimension("2d")}>平面</button>
            <button type="button" aria-pressed={in3d} onClick={() => chooseDimension("3d")}>立體</button>
          </span>
          {in3d ? (
            <label>
              <input type="checkbox" checked={autoRotate} onChange={(ev) => setAutoRotate(ev.target.checked)} />
              自動旋轉
            </label>
          ) : null}
          </div>
        </div>
        {noWebgl ? <p className="research-error" role="alert">{noWebgl}</p> : null}
        {stops.length > 1 ? (
          <div className="graph-time">
            <span className="graph-tool-label" aria-hidden="true">時間 <i>Time</i></span>
            <label>
              顯示到
              <input
                type="range"
                min={0}
                max={lastStop}
                step={1}
                value={stopAt}
                aria-valuetext={stops[stopAt]}
                onChange={(ev) => setStop(Number(ev.target.value))}
              />
            </label>
            <output className="graph-date">{until === null ? `${stops[lastStop]}（全部）` : `${until} 為止`}</output>
          </div>
        ) : null}
        <figure className="graph-figure">
        <div className="graph-canvas" ref={canvasRef}>
          <div className="graph-plate" aria-hidden="true"><span>知識圖譜</span>{plateName}</div>
          <button
            type="button"
            className="graph-reset"
            onClick={() => (in3d ? view3dRef.current?.reset() : fit(drawn.nodes))}
          >
            重設視角
          </button>
          {drawn.nodes.length === 0 ? (
            <div className="graph-empty">{until === null ? "目前沒有可以畫的資料。" : "這一天以前還沒有資料。"}</div>
          ) : in3d ? (
            <>
              <Suspense fallback={<div className="graph-empty">正在載入立體圖…</div>}>
                <Graph3D
                  ref={view3dRef}
                  scope={scope}
                  plan={plan}
                  nodes={drawn.nodes}
                  edges={drawn.edges}
                  highlight={hlSet}
                  active={active}
                  matches={matchSet}
                  selected={sel?.id ?? null}
                  focus={focus}
                  autoRotate={autoRotate}
                  reducedMotion={reducedMotion}
                  onHover={(node, x, y) => {
                    setHovered(node?.id ?? null);
                    if (node) showTip(node, x, y);
                    else hideTip();
                  }}
                  onSelect={(id) => {
                    setSelected(id);
                    if (id === null) {
                      setHovered(null);
                      hideTip();
                    }
                  }}
                  onSettling={setSettling}
                  onFail={setNoWebgl}
                />
              </Suspense>
              <div className="graph-hint">拖曳旋轉，右鍵拖曳平移，滾輪縮放；點一下看詳情</div>
              {settling ? <div className="graph-scale" role="status">排版中…</div> : null}
              {tipBox}
            </>
          ) : (
            <>
              {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- panning, and Escape from any point clears the selection; each point is a button */}
              <svg
                ref={svgRef}
                className={svgClass}
                role="group"
                aria-label="知識圖譜；可用 Tab 鍵逐一瀏覽各個點，按 Enter 開啟詳情"
                style={{ "--k": transform.k } as CSSProperties}
                onPointerDown={onSvgPointerDown}
                onPointerMove={onSvgPointerMove}
                onPointerUp={onSvgPointerUp}
                onPointerCancel={onSvgPointerUp}
                onKeyDown={(ev) => {
                  if (ev.key === "Escape") {
                    setSelected(null);
                    setHovered(null);
                    hideTip();
                  }
                }}
              >
                <defs>
                  {EDGE_ORDER.filter((kind) => EDGE_KINDS[kind].arrow).map((kind) => (
                    <g key={kind}>
                      <marker
                        id={`graph-arrow-${kind}`}
                        viewBox="0 0 10 10"
                        refX={9}
                        refY={5}
                        markerUnits="userSpaceOnUse"
                        markerWidth={10}
                        markerHeight={10}
                        orient="auto"
                      >
                        <path d="M0,1 L10,5 L0,9 Z" fill={EDGE_COLOR[kind]} />
                      </marker>
                      <marker
                        id={`graph-arrow-${kind}-cross`}
                        viewBox="0 0 10 10"
                        refX={9}
                        refY={5}
                        markerUnits="userSpaceOnUse"
                        markerWidth={10}
                        markerHeight={10}
                        orient="auto"
                      >
                        <path d="M0,1 L10,5 L0,9 Z" fill={CROSS_COLOR} />
                      </marker>
                    </g>
                  ))}
                </defs>
                <g transform={`translate(${transform.x},${transform.y}) scale(${transform.k})`}>
                  <g>
                    {drawn.edges.map((edge) => {
                      const source = posById.get(edge.source);
                      const target = posById.get(edge.target);
                      if (!source || !target) return null;
                      const arrow = EDGE_KINDS[edge.kind].arrow;
                      return (
                        <path
                          key={edge.id}
                          className={`graph-edge e-${edge.kind}${edge.cross ? " cross" : ""}${active && (edge.source === active || edge.target === active) ? " hl" : ""}`}
                          d={pathFor(source, target, edge.kind)}
                          markerEnd={arrow ? `url(#graph-arrow-${edge.kind}${edge.cross ? "-cross" : ""})` : undefined}
                        />
                      );
                    })}
                  </g>
                  <g>
                    {drawn.nodes.map((node) => {
                      const r = NODE_KINDS[node.kind].radius;
                      const owner = ownerOf(model, node);
                      const isHl = hlSet.has(node.id);
                      const isMatch = matchSet.has(node.id);
                      const cls = `graph-node kind-${node.kind}`
                        + (isHl ? " hl" : "")
                        + (isMatch ? " match" : "")
                        + (selected === node.id ? " sel" : "")
                        + (node.id === focus ? " focus" : "")
                        + (transform.k >= 1.6 || isHl || isMatch || node.id === focus ? " lab" : "")
                        + (node.deleted ? " deleted" : "");
                      return (
                        <g
                          key={node.id}
                          className={cls}
                          transform={`translate(${node.x ?? 0},${node.y ?? 0})`}
                          tabIndex={0}
                          role="button"
                          aria-label={`${NODE_KINDS[node.kind].name}：${node.label}${owner && node.kind !== "teacher" ? `（${owner}）` : ""}${node.deleted ? "（已刪除）" : ""}`}
                          aria-pressed={selected === node.id}
                          onPointerDown={(ev) => onNodePointerDown(ev, node)}
                          onMouseEnter={(ev) => {
                            setHovered(node.id);
                            showTip(node, ev.clientX, ev.clientY);
                          }}
                          onMouseMove={(ev) => {
                            if (tipNode && tipNode.id === node.id) showTip(node, ev.clientX, ev.clientY);
                          }}
                          onMouseLeave={() => {
                            setHovered(null);
                            hideTip();
                          }}
                          onFocus={(ev) => {
                            setHovered(node.id);
                            const box = ev.currentTarget.getBoundingClientRect();
                            showTip(node, box.left + box.width / 2, box.top);
                          }}
                          onBlur={() => {
                            setHovered(null);
                            hideTip();
                          }}
                          onClick={(ev) => {
                            ev.stopPropagation();
                            if (suppressClick.current) {
                              suppressClick.current = false;
                              return;
                            }
                            selectNode(node);
                          }}
                          onKeyDown={(ev) => {
                            if (ev.key === "Enter" || ev.key === " ") {
                              ev.preventDefault();
                              selectNode(node);
                            }
                          }}
                        >
                          <circle className="graph-ring" r={r * 1.3 + 4} />
                          <path className={`graph-shape k-${node.kind}`} d={shapePath(node.kind, r)} />
                          <text className="graph-label" y={r * 1.3 + 3}>{truncate(node.label)}</text>
                        </g>
                      );
                    })}
                  </g>
                  <g pointerEvents="none">
                    {drawn.nodes.filter((node) => node.kind === "teacher").map((node) => (
                      <text
                        key={`tl-${node.id}`}
                        className={`graph-tlabel${hlSet.has(node.id) ? " hl" : ""}`}
                        transform={`translate(${node.x ?? 0},${(node.y ?? 0) - NODE_KINDS.teacher.radius - 6})`}
                      >
                        {node.label}
                      </text>
                    ))}
                  </g>
                </g>
              </svg>
              <div className="graph-hint">拖曳空白處平移，滾輪縮放；點一下看詳情</div>
              <div className="graph-scale" aria-hidden="true">×{transform.k.toFixed(2)}</div>
              {tipBox}
            </>
          )}
        </div>
        <figcaption className="graph-caption">
          <span className="graph-fig">圖｜{plateName}</span>
          <p className="graph-count" role="status">顯示 {drawn.nodes.length} 個點、{drawn.edges.length} 條線</p>
          {stops.length > 0 ? <span className="graph-date">截至 {until ?? stops[lastStop]}</span> : null}
          {onDownload ? (
            <span className="graph-export">
              <button
                type="button"
                disabled={downloading || !hasContent || in3d}
                title={in3d ? "立體圖只能存成 PNG" : undefined}
                onClick={() => void download("svg")}
              >
                下載 SVG
              </button>
              <button type="button" disabled={downloading || !hasContent} onClick={() => void download("png")}>下載 PNG</button>
            </span>
          ) : null}
        </figcaption>
        {downloadError ? <p className="research-error" role="alert">{downloadError}</p> : null}
        </figure>
        <div className="graph-legend" aria-label="圖例">
          <span className="graph-legend-group">
            <strong>點 <i>Nodes</i></strong>
            {NODE_ORDER.map((kind) => (
              <span className="graph-legend-item" key={kind}>
                <NodeSwatch kind={kind} />
                {NODE_KINDS[kind].name}
              </span>
            ))}
          </span>
          <span className="graph-legend-group">
            <strong>線 <i>Edges</i></strong>
            {EDGE_ORDER.map((kind) => (
              <span className="graph-legend-item" key={kind}>
                <EdgeSwatch kind={kind} />
                {EDGE_KINDS[kind].name}
              </span>
            ))}
            <span className="graph-legend-item">橘紅色＝跨老師；箭頭指向被引用的一方</span>
          </span>
        </div>
      </div>
      <aside className="graph-detail" aria-label="詳情" aria-live="polite">
        <div className="research-detail">
          {sel === null ? (
            <>
              <h2>詳情</h2>
              <p className="research-muted">點選（或用 Tab 鍵移到並按 Enter）圖上的任一個點，這裡會列出它的建立日期、數量與所有關聯。</p>
              <p className="research-muted">拖曳空白處可平移，滾輪可縮放，點本身也可以拖動。</p>
            </>
          ) : (
            <>
              <p className="graph-kind-chip">
                <NodeSwatch kind={sel.kind} />
                {NODE_KINDS[sel.kind].name}
                <code className="graph-id">{sel.id}</code>
              </p>
              <h2>{sel.label || "（未命名）"}</h2>
              <dl className="graph-detail-dl">
                <dt>老師</dt>
                <dd>
                  {ownerOf(model, sel)
                    ? `${ownerOf(model, sel)}${sel.kind === "resource" ? "（分享者）" : ""}`
                    : "無（平台或公共）"}
                </dd>
                <dt>建立日期</dt>
                <dd>{formatDate(sel.created_at)}</dd>
                {sel.deleted ? (
                  <>
                    <dt>狀態</dt>
                    <dd>已刪除</dd>
                  </>
                ) : null}
              </dl>
              <h3>數量</h3>
              <ul className="graph-counts">
                {counts(sel, model).map((line) => <li key={line}>{line}</li>)}
              </ul>
              <h3>關聯</h3>
              {groups.length === 0 ? (
                <p className="research-muted">目前篩選下，沒有看得到的關聯。</p>
              ) : (
                groups.map((group) => (
                  <div key={`${group.kind}:${group.direction}`}>
                    <h4>{group.title}（{EDGE_KINDS[group.kind].name}）</h4>
                    <ul className="graph-conn-list">
                      {group.items.map((item) => {
                        const owner = ownerOf(model, item.node);
                        return (
                          <li key={item.node.id}>
                            <button
                              type="button"
                              onClick={() => {
                                selectNode(item.node);
                                const point = posById.get(item.node.id);
                                if (point) centerOn(point);
                              }}
                            >
                              {item.node.label || "（未命名）"}{" "}
                              <span className="research-muted">
                                {NODE_KINDS[item.node.kind].name}
                                {owner && item.node.kind !== "teacher" ? ` · ${owner}` : ""}
                                {item.cross ? " · 跨老師" : ""}
                              </span>
                            </button>
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                ))
              )}
              {sel.kind === "teacher" && sel.teacher_id !== null && sel.id !== focus ? (
                <div className="research-controls">
                  <button
                    type="button"
                    className="research-primary"
                    onClick={() => onOpenTeacher({ id: sel.teacher_id!, research_id: sel.label })}
                  >
                    看這位老師
                  </button>
                </div>
              ) : null}
              {sel.kind === "worksheet" ? (
                <div className="research-controls">
                  {sel.id !== focus ? (
                    <button type="button" className="research-primary" onClick={openWorksheet(sel, "graph")}>
                      看脈絡圖
                    </button>
                  ) : null}
                  <button type="button" onClick={openWorksheet(sel, "list")}>看製作歷程</button>
                </div>
              ) : null}
            </>
          )}
        </div>
      </aside>
    </div>
  );
}
