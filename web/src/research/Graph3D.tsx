// The research graph in three dimensions: loaded only when the PI switches the graph to 3D, so
// three.js stays out of the dashboard's first download. The 2D view keeps the filters, search,
// time slider, detail panel and download; this draws what they leave and reports hovers and clicks.
import { useEffect, useImperativeHandle, useRef } from "react";
import type { JSX, KeyboardEvent as ReactKeyboardEvent, Ref } from "react";
import {
  AmbientLight,
  BoxGeometry,
  BufferAttribute,
  BufferGeometry,
  Color,
  ConeGeometry,
  CylinderGeometry,
  DirectionalLight,
  DynamicDrawUsage,
  EdgesGeometry,
  Fog,
  IcosahedronGeometry,
  InstancedMesh,
  LineBasicMaterial,
  LineSegments,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshLambertMaterial,
  OctahedronGeometry,
  PerspectiveCamera,
  Quaternion,
  Raycaster,
  Scene,
  SphereGeometry,
  TetrahedronGeometry,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { CSS2DObject, CSS2DRenderer } from "three/examples/jsm/renderers/CSS2DRenderer.js";
import { EDGE_KINDS, NODE_COLOR, NODE_KINDS } from "./graphModel";
import type { GraphNode, ModelEdge, NodeKind } from "./graphModel";
import { SOLID, bounds, edgeColor, mix, startLayout3d } from "./graphLayout3d";
import type { Layout3D, Plan3, Solid } from "./graphLayout3d";

export interface Graph3DHandle {
  /** Turns the camera back to the starting angle, framing everything drawn. */
  reset(): void;
  /** A PNG of the view as it stands, at twice the screen's size, with the teachers' labels. */
  snapshot(): Promise<Uint8Array<ArrayBuffer>>;
}

/** What is drawn and how it is marked: the 2D view's state, passed down. */
export interface Paint {
  nodes: GraphNode[];
  edges: ModelEdge[];
  /** The hovered or selected point and its neighbours; empty when there is neither. */
  highlight: Set<string>;
  active: string | null;
  matches: Set<string>;
  selected: string | null;
  focus: string | null;
}

export interface Graph3DProps extends Paint {
  ref?: Ref<Graph3DHandle>;
  /** Everything the layout places; the filters only hide points, so nothing jumps. */
  scope: { nodes: GraphNode[]; edges: ModelEdge[] };
  plan: Plan3;
  autoRotate: boolean;
  reducedMotion: boolean;
  onHover: (node: GraphNode | null, clientX: number, clientY: number) => void;
  onSelect: (id: string | null) => void;
  /** The layout started moving (true) or settled (false). */
  onSettling: (settling: boolean) => void;
  /** The browser cannot draw 3D (no WebGL). */
  onFail: (message: string) => void;
}

type Events = Pick<Graph3DProps, "onHover" | "onSelect" | "onSettling">;
type NodeMesh = Mesh<BufferGeometry, MeshLambertMaterial>;

const START = new Vector3(0.35, 0.3, 1).normalize();
/** Milliseconds of layout per frame: most of a frame, so the page keeps responding. */
const STEP_BUDGET = 14;
const ARROW_LENGTH = 9;
const MAX_MATCH_LABELS = 40;
/** Pixels from the pointer within which a point that is not under it still counts as clicked. */
const PICK_REACH = 10;

function solidGeometry(solid: Solid): BufferGeometry {
  switch (solid) {
    case "sphere": return new SphereGeometry(1, 24, 16);
    case "box": return new BoxGeometry(1.7, 1.7, 1.7);
    case "cube": return new BoxGeometry(1.5, 1.5, 1.5);
    case "octahedron": return new OctahedronGeometry(1.25);
    case "tetrahedron": return new TetrahedronGeometry(1.3);
    case "hexprism": return new CylinderGeometry(1, 1, 0.9, 6);
    case "icosahedron": return new IcosahedronGeometry(1.15);
  }
}

const easeInOut = (t: number) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);

class World {
  private readonly host: HTMLDivElement;
  private readonly events: () => Events;
  private readonly reducedMotion: boolean;
  private readonly renderer: WebGLRenderer;
  private readonly labels: CSS2DRenderer;
  private readonly scene = new Scene();
  private readonly camera = new PerspectiveCamera(42, 1, 1, 10000);
  private readonly controls: OrbitControls;
  private readonly fog: Fog;
  private readonly paper: string;
  private readonly ink: string;
  private readonly accent: string;
  private readonly mono: string;
  private readonly geometries = new Map<Solid, BufferGeometry>();
  private readonly outline: BufferGeometry;
  private readonly meshes = new Map<string, NodeMesh>();
  private visibleMeshes: NodeMesh[] = [];
  private readonly lines: LineSegments<BufferGeometry, LineBasicMaterial>;
  private lineEdges: ModelEdge[] = [];
  private arrows: InstancedMesh<ConeGeometry, MeshBasicMaterial>;
  private readonly arrowGeometry: ConeGeometry;
  private readonly selHalo: Mesh<IcosahedronGeometry, MeshBasicMaterial>;
  private readonly focusHalo: Mesh<IcosahedronGeometry, MeshBasicMaterial>;
  private readonly labelled = new Map<string, CSS2DObject>();
  /** Labelled points faded because another point is hovered or selected. */
  private readonly dimLabels = new Set<string>();
  private layout: Layout3D | null = null;
  private settling = false;
  private view: Paint = {
    nodes: [], edges: [], highlight: new Set(), active: null, matches: new Set(), selected: null, focus: null,
  };
  private radius = 300;
  private fly: { start: number; target: [Vector3, Vector3]; camera: [Vector3, Vector3] } | null = null;
  /** The PI turned or zoomed the camera: a settling layout no longer refits the view. */
  private touched = false;
  private dirty = true;
  private raf = 0;
  private readonly raycaster = new Raycaster();
  private hoverId: string | null = null;
  private pendingMove: { x: number; y: number } | null = null;
  private down: { x: number; y: number } | null = null;
  private readonly resize: ResizeObserver;
  private readonly cleanups: (() => void)[] = [];

  constructor(host: HTMLDivElement, events: () => Events, reducedMotion: boolean) {
    this.host = host;
    this.events = events;
    this.reducedMotion = reducedMotion;
    const style = getComputedStyle(host);
    const css = (name: string, fallback: string) => style.getPropertyValue(name).trim() || fallback;
    this.paper = css("--g-paper", "#fbfaf6");
    this.ink = css("--g-ink", "#1b2126");
    this.accent = css("--g-accent", "#1f4e79");
    this.mono = css("--g-mono", "monospace");

    this.renderer = new WebGLRenderer({ antialias: true });
    this.renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
    this.renderer.domElement.className = "graph3d-canvas";
    host.appendChild(this.renderer.domElement);
    this.labels = new CSS2DRenderer();
    this.labels.domElement.className = "graph3d-labels";
    host.appendChild(this.labels.domElement);

    this.scene.background = new Color(this.paper);
    this.fog = new Fog(this.paper, 400, 2000);
    this.scene.fog = this.fog;
    this.scene.add(new AmbientLight(0xffffff, 1.5));
    const sun = new DirectionalLight(0xffffff, 1.9);
    sun.position.set(0.6, 1, 0.8);
    this.camera.add(sun);
    this.scene.add(this.camera);

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = !reducedMotion;
    this.controls.dampingFactor = 0.08;
    this.controls.autoRotateSpeed = 0.6;
    this.controls.listenToKeyEvents(host);
    const touch = () => { this.touched = true; this.fly = null; };
    this.controls.addEventListener("start", touch);
    this.cleanups.push(() => this.controls.removeEventListener("start", touch));

    for (const solid of new Set(Object.values(SOLID))) this.geometries.set(solid, solidGeometry(solid));
    this.outline = new EdgesGeometry(this.geometries.get("octahedron")!);

    this.lines = new LineSegments(new BufferGeometry(), new LineBasicMaterial({ vertexColors: true }));
    this.scene.add(this.lines);
    this.arrowGeometry = new ConeGeometry(3, ARROW_LENGTH, 10);
    this.arrowGeometry.translate(0, -ARROW_LENGTH / 2, 0);
    this.arrows = this.makeArrows(64);

    const halo = (color: string, opacity: number) => {
      const mesh = new Mesh(
        new IcosahedronGeometry(1, 1),
        new MeshBasicMaterial({ color, wireframe: true, transparent: true, opacity, depthWrite: false }),
      );
      mesh.visible = false;
      this.scene.add(mesh);
      return mesh;
    };
    this.selHalo = halo(this.ink, 0.55);
    this.focusHalo = halo(this.accent, 0.35);

    const canvas = this.renderer.domElement;
    const listen = <K extends keyof HTMLElementEventMap>(type: K, fn: (ev: HTMLElementEventMap[K]) => void) => {
      canvas.addEventListener(type, fn);
      this.cleanups.push(() => canvas.removeEventListener(type, fn));
    };
    listen("pointermove", (ev) => {
      if (ev.buttons) {
        if (this.hoverId !== null) this.setHover(null, 0, 0);
        return;
      }
      this.pendingMove = { x: ev.clientX, y: ev.clientY };
    });
    listen("pointerdown", (ev) => { this.down = { x: ev.clientX, y: ev.clientY }; });
    listen("pointerup", (ev) => {
      const down = this.down;
      this.down = null;
      if (!down || Math.abs(ev.clientX - down.x) + Math.abs(ev.clientY - down.y) > 4) return;
      this.events().onSelect(this.pick(ev.clientX, ev.clientY)?.userData.id ?? null);
    });
    listen("pointerleave", () => {
      this.pendingMove = null;
      if (this.hoverId !== null) this.setHover(null, 0, 0);
    });

    this.resize = new ResizeObserver(() => this.setSize());
    this.resize.observe(host);
    this.setSize();
    this.raf = requestAnimationFrame(this.loop);
  }

  private makeArrows(capacity: number) {
    const mesh = new InstancedMesh(this.arrowGeometry, new MeshBasicMaterial(), capacity);
    mesh.instanceMatrix.setUsage(DynamicDrawUsage);
    mesh.count = 0;
    this.scene.add(mesh);
    return mesh;
  }

  private setSize() {
    const width = Math.max(1, this.host.clientWidth);
    const height = Math.max(1, this.host.clientHeight);
    this.renderer.setSize(width, height, false);
    this.labels.setSize(width, height);
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
    this.dirty = true;
  }

  private readonly loop = (now: number) => {
    this.raf = requestAnimationFrame(this.loop);
    if (this.layout && this.settling) {
      this.settling = this.layout.step(STEP_BUDGET);
      if (!this.reducedMotion || !this.settling) {
        this.place();
        this.dirty = true;
      }
      if (!this.settling) {
        this.events().onSettling(false);
        if (!this.touched) this.fit(!this.reducedMotion);
      }
    }
    if (this.fly) {
      const t = Math.min(1, (now - this.fly.start) / 450);
      const k = easeInOut(t);
      this.controls.target.lerpVectors(this.fly.target[0], this.fly.target[1], k);
      this.camera.position.lerpVectors(this.fly.camera[0], this.fly.camera[1], k);
      if (t >= 1) this.fly = null;
      this.dirty = true;
    }
    if (this.controls.update()) this.dirty = true;
    if (this.pendingMove) {
      const { x, y } = this.pendingMove;
      this.pendingMove = null;
      const node = this.pick(x, y);
      this.setHover(node ?? null, x, y);
    }
    if (this.dirty && !(this.reducedMotion && this.settling)) this.render();
  };

  private render() {
    this.dirty = false;
    const distance = this.camera.position.distanceTo(this.controls.target);
    this.fog.near = Math.max(1, distance - this.radius * 0.4);
    this.fog.far = distance + this.radius * 2.2;
    this.renderer.render(this.scene, this.camera);
    // Labels are HTML, out of the fog's reach: fade the far ones as the fog fades their points.
    const span = Math.max(1, this.fog.far - this.fog.near);
    for (const [id, label] of this.labelled) {
      const mesh = this.meshes.get(id);
      if (!mesh) continue;
      const depth = Math.min(1, Math.max(0, (mesh.position.distanceTo(this.camera.position) - this.fog.near) / span));
      label.element.style.opacity = String((this.dimLabels.has(id) ? 0.3 : 1) * (1 - depth * 0.8));
    }
    this.labels.render(this.scene, this.camera);
  }

  private pick(clientX: number, clientY: number): NodeMesh | undefined {
    const rect = this.renderer.domElement.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return undefined;
    const ndc = new Vector2(((clientX - rect.left) / rect.width) * 2 - 1, -((clientY - rect.top) / rect.height) * 2 + 1);
    this.raycaster.setFromCamera(ndc, this.camera);
    const hit = this.raycaster.intersectObjects<NodeMesh>(this.visibleMeshes, false)[0]?.object;
    if (hit) return hit;
    // A far point is a few pixels across: take the nearest one within reach of the pointer.
    let best: NodeMesh | undefined;
    let bestDistance = PICK_REACH;
    const at = new Vector3();
    for (const mesh of this.visibleMeshes) {
      at.copy(mesh.position).project(this.camera);
      if (at.z < -1 || at.z > 1) continue;
      const x = ((at.x + 1) / 2) * rect.width + rect.left;
      const y = ((1 - at.y) / 2) * rect.height + rect.top;
      const distance = Math.hypot(x - clientX, y - clientY);
      if (distance < bestDistance) {
        best = mesh;
        bestDistance = distance;
      }
    }
    return best;
  }

  private setHover(mesh: NodeMesh | null, x: number, y: number) {
    const id = (mesh?.userData.id as string | undefined) ?? null;
    if (id === null && this.hoverId === null) return;
    this.hoverId = id;
    this.renderer.domElement.style.cursor = id === null ? "" : "pointer";
    this.events().onHover((mesh?.userData.node as GraphNode | undefined) ?? null, x, y);
  }

  /** New points, laid out from scratch. */
  setLayout(layout: Layout3D) {
    for (const label of this.labelled.values()) label.element.remove();
    this.labelled.clear();
    this.dimLabels.clear();
    for (const mesh of this.meshes.values()) {
      this.scene.remove(mesh);
      this.disposeMesh(mesh);
    }
    this.meshes.clear();
    for (const [id, node] of layout.placed) {
      const mesh: NodeMesh = new Mesh(
        this.geometries.get(SOLID[node.kind])!,
        new MeshLambertMaterial({ color: NODE_COLOR[node.kind], transparent: true }),
      );
      mesh.userData = { id, node };
      if (node.kind === "platform_material") {
        mesh.add(new LineSegments(this.outline, new LineBasicMaterial({ color: "#6b5a00" })));
      }
      this.meshes.set(id, mesh);
      this.scene.add(mesh);
    }
    this.layout = layout;
    this.settling = true;
    this.touched = false;
    this.events().onSettling(true);
    this.paint(this.view);
    this.fit(false);
  }

  private disposeMesh(mesh: NodeMesh) {
    mesh.material.dispose();
    for (const child of mesh.children) {
      if (child instanceof LineSegments) (child.material as LineBasicMaterial).dispose();
    }
  }

  /** Moves the meshes, lines, arrows and halos to where the layout has put the points. */
  private place() {
    const placed = this.layout?.placed;
    if (!placed) return;
    for (const [id, mesh] of this.meshes) {
      const p = placed.get(id);
      if (p) mesh.position.set(p.x ?? 0, p.y ?? 0, p.z ?? 0);
    }
    const positions = new Float32Array(this.lineEdges.length * 6);
    const matrix = new Matrix4();
    const turn = new Quaternion();
    const up = new Vector3(0, 1, 0);
    const scale = new Vector3(1, 1, 1);
    let arrow = 0;
    this.lineEdges.forEach((edge, i) => {
      const a = this.meshes.get(edge.source)!.position;
      const b = this.meshes.get(edge.target)!.position;
      const dir = new Vector3().subVectors(b, a);
      const length = dir.length() || 1;
      dir.divideScalar(length);
      const arrowed = EDGE_KINDS[edge.kind].arrow;
      const gap = arrowed ? Math.min(length * 0.45, NODE_KINDS[this.kindOf(edge.target)].radius * 1.25 + 1) : 0;
      const end = b.clone().addScaledVector(dir, -gap);
      positions.set([a.x, a.y, a.z, end.x, end.y, end.z], i * 6);
      if (arrowed) {
        turn.setFromUnitVectors(up, dir);
        matrix.compose(end, turn, scale);
        this.arrows.setMatrixAt(arrow, matrix);
        arrow += 1;
      }
    });
    this.lines.geometry.setAttribute("position", new BufferAttribute(positions, 3));
    this.lines.geometry.computeBoundingSphere();
    this.arrows.count = arrow;
    this.arrows.instanceMatrix.needsUpdate = true;
    this.arrows.computeBoundingSphere();
    this.placeHalo(this.selHalo, this.view.selected, 1.75);
    this.placeHalo(this.focusHalo, this.view.focus, 2.2);
  }

  private kindOf(id: string): NodeKind {
    const node = this.meshes.get(id)?.userData.node as GraphNode | undefined;
    return node?.kind ?? "worksheet";
  }

  private placeHalo(halo: Mesh, id: string | null, size: number) {
    const mesh = id === null ? undefined : this.meshes.get(id);
    halo.visible = mesh?.visible ?? false;
    if (!mesh) return;
    halo.position.copy(mesh.position);
    halo.scale.setScalar(NODE_KINDS[this.kindOf(id!)].radius * size);
  }

  /** Shows, fades and marks what the 2D view's state says. */
  paint(view: Paint) {
    this.view = view;
    const drawn = new Set(view.nodes.map((node) => node.id));
    const dimming = view.highlight.size > 0;
    const searching = view.matches.size > 0 && !dimming;
    this.visibleMeshes = [];
    for (const [id, mesh] of this.meshes) {
      mesh.visible = drawn.has(id);
      if (!mesh.visible) continue;
      this.visibleMeshes.push(mesh);
      const node = mesh.userData.node as GraphNode;
      const match = view.matches.has(id);
      let opacity = node.deleted ? 0.45 : 1;
      if (dimming && !view.highlight.has(id)) opacity = 0.12;
      else if (searching && !match) opacity = 0.2;
      mesh.material.opacity = opacity;
      mesh.material.depthWrite = opacity > 0.5;
      mesh.material.emissive.set(match ? this.accent : "#000000");
      mesh.material.emissiveIntensity = match ? 0.5 : 0;
      mesh.scale.setScalar(NODE_KINDS[node.kind].radius * (match ? 1.35 : 1));
    }

    this.lineEdges = view.edges.filter((edge) => drawn.has(edge.source) && drawn.has(edge.target)
      && this.meshes.has(edge.source) && this.meshes.has(edge.target));
    const arrowed = this.lineEdges.filter((edge) => EDGE_KINDS[edge.kind].arrow);
    if (arrowed.length > this.arrows.instanceMatrix.count) {
      this.scene.remove(this.arrows);
      this.arrows.material.dispose();
      this.arrows.dispose();
      this.arrows = this.makeArrows(Math.max(arrowed.length, this.arrows.instanceMatrix.count * 2));
    }
    const colors = new Float32Array(this.lineEdges.length * 6);
    const color = new Color();
    let arrow = 0;
    this.lineEdges.forEach((edge, i) => {
      const touches = view.active !== null && (edge.source === view.active || edge.target === view.active);
      let fade = edge.kind === "own" ? 0.6 : edge.cross ? 0.25 : 0.1;
      if (dimming) fade = touches ? 0 : 0.93;
      else if (searching) fade = Math.max(fade, 0.75);
      color.set(mix(edgeColor(edge), this.paper, fade));
      colors.set([color.r, color.g, color.b, color.r, color.g, color.b], i * 6);
      if (EDGE_KINDS[edge.kind].arrow) {
        this.arrows.setColorAt(arrow, color);
        arrow += 1;
      }
    });
    this.lines.geometry.setAttribute("color", new BufferAttribute(colors, 3));
    if (this.arrows.instanceColor) this.arrows.instanceColor.needsUpdate = true;

    this.syncLabels(view, drawn, dimming);
    this.place();
    this.dirty = true;
  }

  private syncLabels(view: Paint, drawn: Set<string>, dimming: boolean) {
    const want = new Map<string, "teacher" | "point">();
    for (const mesh of this.visibleMeshes) {
      const node = mesh.userData.node as GraphNode;
      if (node.kind === "teacher") want.set(node.id, "teacher");
    }
    for (const id of [view.active, view.selected, view.focus]) {
      if (id !== null && drawn.has(id) && !want.has(id)) want.set(id, "point");
    }
    let matchLabels = 0;
    for (const id of view.matches) {
      if (matchLabels >= MAX_MATCH_LABELS) break;
      if (drawn.has(id) && !want.has(id)) {
        want.set(id, "point");
        matchLabels += 1;
      }
    }
    for (const [id, label] of this.labelled) {
      if (want.has(id)) continue;
      this.dimLabels.delete(id);
      label.removeFromParent();
      label.element.remove();
      this.labelled.delete(id);
    }
    for (const [id, kind] of want) {
      const mesh = this.meshes.get(id);
      if (!mesh) continue;
      let label = this.labelled.get(id);
      if (!label) {
        const node = mesh.userData.node as GraphNode;
        const el = document.createElement("div");
        el.textContent = node.label.length > 18 ? `${node.label.slice(0, 17)}…` : node.label;
        label = new CSS2DObject(el);
        label.position.set(0, kind === "teacher" ? -1.9 : -1.7, 0);
        label.center.set(0.5, 0);
        mesh.add(label);
        this.labelled.set(id, label);
      }
      label.element.className = `graph3d-label ${kind}`;
      if (dimming && !view.highlight.has(id)) this.dimLabels.add(id);
      else this.dimLabels.delete(id);
    }
  }

  /** Frames every drawn point; `restart` also turns back to the starting angle. */
  fit(restart: boolean) {
    const points = this.visibleMeshes.map((mesh) => mesh.position);
    const { center, radius } = bounds(points.map((p) => ({ x: p.x, y: p.y, z: p.z })));
    this.radius = radius;
    const vertical = (this.camera.fov * Math.PI) / 180;
    const horizontal = 2 * Math.atan(Math.tan(vertical / 2) * this.camera.aspect);
    // The bounding sphere is generous: most graphs fill it unevenly, so frame a little tighter.
    const distance = (radius * 0.95) / Math.sin(Math.min(vertical, horizontal) / 2);
    const direction = restart
      ? START.clone()
      : this.camera.position.clone().sub(this.controls.target).normalize();
    if (direction.lengthSq() === 0) direction.copy(START);
    const target = new Vector3(center.x, center.y, center.z);
    const position = target.clone().addScaledVector(direction, distance);
    this.camera.near = Math.max(1, distance / 100);
    this.camera.far = distance + radius * 8;
    this.camera.updateProjectionMatrix();
    this.controls.minDistance = Math.max(10, radius * 0.05);
    this.controls.maxDistance = distance * 4;
    this.moveTo(target, position);
  }

  /** Turns the camera to look at the selected point, keeping its angle and distance. */
  lookAt(id: string) {
    const mesh = this.meshes.get(id);
    if (!mesh?.visible) return;
    const shift = mesh.position.clone().sub(this.controls.target);
    this.moveTo(mesh.position.clone(), this.camera.position.clone().add(shift));
  }

  private moveTo(target: Vector3, position: Vector3) {
    if (this.reducedMotion || this.camera.position.lengthSq() === 0) {
      this.controls.target.copy(target);
      this.camera.position.copy(position);
      this.fly = null;
    } else {
      this.fly = {
        start: performance.now(),
        target: [this.controls.target.clone(), target],
        camera: [this.camera.position.clone(), position],
      };
    }
    this.dirty = true;
  }

  zoom(factor: number) {
    const offset = this.camera.position.clone().sub(this.controls.target).multiplyScalar(factor);
    const length = Math.min(this.controls.maxDistance, Math.max(this.controls.minDistance, offset.length()));
    this.camera.position.copy(this.controls.target).add(offset.setLength(length));
    this.touched = true;
    this.dirty = true;
  }

  setAutoRotate(on: boolean) {
    this.controls.autoRotate = on;
    this.dirty = true;
  }

  async snapshot(): Promise<Uint8Array<ArrayBuffer>> {
    const width = Math.max(1, this.host.clientWidth);
    const height = Math.max(1, this.host.clientHeight);
    const ratio = this.renderer.getPixelRatio();
    this.renderer.setPixelRatio(2);
    this.renderer.setSize(width, height, false);
    this.renderer.render(this.scene, this.camera);
    const out = document.createElement("canvas");
    out.width = width * 2;
    out.height = height * 2;
    const ctx = out.getContext("2d");
    if (!ctx) throw new Error("無法產生圖檔。");
    ctx.drawImage(this.renderer.domElement, 0, 0, out.width, out.height);
    this.renderer.setPixelRatio(ratio);
    this.renderer.setSize(width, height, false);
    this.dirty = true;
    // The labels are HTML over the canvas: draw the teachers' (and the marked points') on.
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    ctx.lineJoin = "round";
    for (const [id, label] of this.labelled) {
      const mesh = this.meshes.get(id);
      if (!mesh?.visible) continue;
      const at = label.getWorldPosition(new Vector3()).project(this.camera);
      if (at.z < -1 || at.z > 1) continue;
      const teacher = (mesh.userData.node as GraphNode).kind === "teacher";
      ctx.font = `${teacher ? 600 : 400} ${teacher ? 24 : 20}px ${this.mono}`;
      ctx.globalAlpha = Number(label.element.style.opacity || "1");
      ctx.lineWidth = 7;
      ctx.strokeStyle = this.paper;
      ctx.fillStyle = this.ink;
      const x = ((at.x + 1) / 2) * out.width;
      const y = ((1 - at.y) / 2) * out.height;
      ctx.strokeText(label.element.textContent ?? "", x, y);
      ctx.fillText(label.element.textContent ?? "", x, y);
    }
    const blob = await new Promise<Blob | null>((resolve) => out.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("無法產生圖檔。");
    return new Uint8Array(await blob.arrayBuffer());
  }

  dispose() {
    cancelAnimationFrame(this.raf);
    this.resize.disconnect();
    for (const cleanup of this.cleanups) cleanup();
    this.controls.dispose();
    for (const mesh of this.meshes.values()) this.disposeMesh(mesh);
    for (const geometry of this.geometries.values()) geometry.dispose();
    this.outline.dispose();
    this.lines.geometry.dispose();
    this.lines.material.dispose();
    this.arrows.material.dispose();
    this.arrows.dispose();
    this.arrowGeometry.dispose();
    for (const halo of [this.selHalo, this.focusHalo]) {
      halo.geometry.dispose();
      halo.material.dispose();
    }
    this.renderer.dispose();
    this.renderer.domElement.remove();
    this.labels.domElement.remove();
  }
}

export default function Graph3D(props: Graph3DProps): JSX.Element {
  const { ref, scope, plan, nodes, edges, highlight, active, matches, selected, focus, autoRotate, reducedMotion } = props;
  const hostRef = useRef<HTMLDivElement | null>(null);
  const worldRef = useRef<World | null>(null);
  const events = useRef<Events>(props);
  const onFail = useRef(props.onFail);
  useEffect(() => {
    events.current = props;
    onFail.current = props.onFail;
  });

  // The renderer, camera and controls live as long as the view.
  useEffect(() => {
    const host = hostRef.current;
    if (!host) return undefined;
    let world: World;
    try {
      world = new World(host, () => events.current, reducedMotion);
    } catch {
      onFail.current("這個瀏覽器無法顯示立體圖（不支援 WebGL），請改用平面圖。");
      return undefined;
    }
    worldRef.current = world;
    return () => {
      world.dispose();
      worldRef.current = null;
    };
  }, [reducedMotion]);

  // What to draw comes first: a new layout then shows and frames exactly that.
  useEffect(() => {
    worldRef.current?.paint({ nodes, edges, highlight, active, matches, selected, focus });
  }, [nodes, edges, highlight, active, matches, selected, focus, reducedMotion]);

  // A new scope or plan: new points, laid out from scratch.
  useEffect(() => {
    worldRef.current?.setLayout(startLayout3d(scope.nodes, scope.edges, plan));
  }, [scope, plan, reducedMotion]);

  useEffect(() => {
    if (selected !== null) worldRef.current?.lookAt(selected);
  }, [selected]);

  useEffect(() => {
    worldRef.current?.setAutoRotate(autoRotate);
  }, [autoRotate, reducedMotion]);

  useImperativeHandle(ref, () => ({
    reset: () => worldRef.current?.fit(true),
    snapshot: () => (worldRef.current ? worldRef.current.snapshot() : Promise.reject(new Error("立體圖還沒準備好。"))),
  }), []);

  const onKeyDown = (ev: ReactKeyboardEvent<HTMLDivElement>) => {
    if (ev.key === "Escape") props.onSelect(null);
    else if (ev.key === "+" || ev.key === "=") worldRef.current?.zoom(0.8);
    else if (ev.key === "-" || ev.key === "_") worldRef.current?.zoom(1.25);
    else return;
    ev.preventDefault();
  };

  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/no-noninteractive-tabindex -- a canvas the keyboard turns and zooms (role application); its points are reached from the detail panel or the 2D view
    <div tabIndex={0}
      ref={hostRef}
      className="graph3d"
      role="application"
      aria-label="立體知識圖譜。滑鼠拖曳旋轉、右鍵拖曳平移、滾輪縮放，點一下看詳情；鍵盤方向鍵平移、Shift 加方向鍵旋轉、加減號縮放。要用鍵盤逐一瀏覽各個點請改用平面圖。"
      onKeyDown={onKeyDown}
    />
  );
}
