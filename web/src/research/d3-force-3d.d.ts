// The parts of d3-force-3d the 3D research graph uses (the package has no types of its own).
// It is d3-force with a z axis: the same API, plus forceZ and a dimension count.
declare module "d3-force-3d" {
  export interface SimulationNode3D {
    index?: number;
    x?: number;
    y?: number;
    z?: number;
    vx?: number;
    vy?: number;
    vz?: number;
    fx?: number | null;
    fy?: number | null;
    fz?: number | null;
  }
  export interface SimulationLink3D<N extends SimulationNode3D> {
    source: string | N;
    target: string | N;
    index?: number;
  }
  type Accessor<T, R> = R | ((datum: T, index: number, data: T[]) => R);

  export interface Force<N extends SimulationNode3D> {
    (alpha: number): void;
    initialize?(nodes: N[], ...rest: unknown[]): void;
  }
  export interface Simulation<N extends SimulationNode3D> {
    tick(iterations?: number): this;
    stop(): this;
    restart(): this;
    alpha(): number;
    alpha(alpha: number): this;
    alphaDecay(decay: number): this;
    velocityDecay(decay: number): this;
    nodes(): N[];
    force(name: string, force: Force<N> | null): this;
    on(type: string, listener: (() => void) | null): this;
  }
  export function forceSimulation<N extends SimulationNode3D>(nodes?: N[], numDimensions?: 1 | 2 | 3): Simulation<N>;

  export interface LinkForce<N extends SimulationNode3D, L extends SimulationLink3D<N>> extends Force<N> {
    id(id: (node: N) => string): this;
    distance(distance: Accessor<L, number>): this;
    strength(strength: Accessor<L, number>): this;
  }
  export function forceLink<N extends SimulationNode3D, L extends SimulationLink3D<N>>(links?: L[]): LinkForce<N, L>;

  export interface ManyBodyForce<N extends SimulationNode3D> extends Force<N> {
    strength(strength: Accessor<N, number>): this;
    distanceMax(distance: number): this;
  }
  export function forceManyBody<N extends SimulationNode3D>(): ManyBodyForce<N>;

  export interface CollideForce<N extends SimulationNode3D> extends Force<N> {
    iterations(iterations: number): this;
  }
  export function forceCollide<N extends SimulationNode3D>(radius?: Accessor<N, number>): CollideForce<N>;

  export interface PositionForce<N extends SimulationNode3D> extends Force<N> {
    strength(strength: Accessor<N, number>): this;
  }
  export function forceX<N extends SimulationNode3D>(x?: Accessor<N, number>): PositionForce<N>;
  export function forceY<N extends SimulationNode3D>(y?: Accessor<N, number>): PositionForce<N>;
  export function forceZ<N extends SimulationNode3D>(z?: Accessor<N, number>): PositionForce<N>;
}
