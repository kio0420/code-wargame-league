import wasmUrl from '../../../target/wasm32-unknown-unknown/release/game_wasm.wasm?url';

export type Cell = [number, number];
export type Side = 'red' | 'blue';
export type Kind = 'infantry' | 'armor' | 'artillery' | 'recon' | 'engineer';
export type Terrain = 'plain' | 'road' | 'forest' | 'mountain' | 'city' | 'river';

export interface KindRules {
  kind: Kind;
  hp: number;
  attack: number;
  defense: number;
  movement: number;
  points: number;
  sight: number;
  range: number;
  cost: number;
  max_fort: number;
  move_cost: Record<Terrain, number | null>;
  guard: Record<Terrain, number>;
}

export interface Rules {
  engine: number;
  budget: number;
  max_turns: number;
  city_points: number;
  hq_hold: number;
  weakened_after: number;
  weakened_attack: number;
  starve_after: number;
  starve_percent: number;
  kinds: KindRules[];
}

export interface Placement {
  kind: Kind;
  at: Cell;
}

export interface MapInfo {
  width: number;
  height: number;
  terrain: Terrain[];
  hq: [Cell, Cell];
  zone: Cell[];
  suggested: Placement[];
}

export interface Unit {
  id: number;
  kind: Kind;
  hp: number;
  at: Cell;
  blocked: boolean;
  cut: number;
}

export type Enemy = Pick<Unit, 'id' | 'kind' | 'hp' | 'at'>;

export interface State {
  turn: number;
  scores: [number, number];
  units: Unit[];
  enemies: Enemy[];
  cities: { at: Cell; owner: Side | null; visible: boolean }[];
  works: { at: Cell; fort: number; bridge: boolean }[];
  visible: Cell[];
  supply: Cell[];
  outcome: { winner: Side | null; by: 'headquarters' | 'score' | 'draw' } | null;
  hash: string;
}

export interface UnitName {
  side: Side;
  id: number;
  kind: Kind;
}

export type GameEvent =
  | { type: 'invalid'; unit: number; reason: string }
  | { type: 'damaged'; attacker: UnitName | null; from: Cell | null; ranged: boolean; target: UnitName; at: Cell; amount: number }
  | { type: 'missed'; attacker: UnitName; from: Cell; ranged: boolean; at: Cell }
  | { type: 'destroyed'; unit: UnitName; at: Cell }
  | { type: 'moved'; unit: UnitName; steps: (Cell | null)[] }
  | { type: 'blocked'; unit: UnitName; at: Cell }
  | { type: 'captured'; by: Side; at: Cell }
  | { type: 'fortified'; unit: UnitName; at: Cell; level: number }
  | { type: 'bridge'; unit: UnitName; at: Cell }
  | { type: 'supply_lost' | 'supply_restored'; unit: UnitName }
  | { type: 'starved'; unit: UnitName; amount: number };

export type Command =
  | { type: 'hold' }
  | { type: 'move'; path: Cell[] }
  | { type: 'attack'; at: Cell }
  | { type: 'fortify' }
  | { type: 'build_bridge'; at: Cell };

export type Order = { unit: number } & Command;

export interface Reach {
  at: Cell;
  path: Cell[];
  cost: number;
  crowded: boolean;
}

interface Exports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  call(ptr: number, len: number): bigint;
}

export class Engine {
  private constructor(private readonly wasm: Exports) {}

  static async load(): Promise<Engine> {
    const embedded = (globalThis as { __ENGINE__?: string }).__ENGINE__;
    const bytes = embedded
      ? Uint8Array.from(atob(embedded), (c) => c.charCodeAt(0))
      : new Uint8Array(await (await fetch(wasmUrl)).arrayBuffer());
    const { instance } = await WebAssembly.instantiate(bytes);
    return new Engine(instance.exports as Exports);
  }

  private call<T>(request: object): T {
    const input = new TextEncoder().encode(JSON.stringify(request));
    const ptr = this.wasm.alloc(input.length);
    new Uint8Array(this.wasm.memory.buffer, ptr, input.length).set(input);
    const packed = BigInt.asUintN(64, this.wasm.call(ptr, input.length));
    const [at, length] = [Number(packed >> 32n), Number(packed & 0xffffffffn)];
    const text = new TextDecoder().decode(new Uint8Array(this.wasm.memory.buffer, at, length));
    this.wasm.dealloc(at, length);
    const reply = JSON.parse(text) as { ok?: T; error?: string };
    if (reply.error !== undefined) throw new Error(reply.error);
    return reply.ok as T;
  }

  rules = () => this.call<Rules>({ op: 'rules' });
  map = (map: string) => this.call<MapInfo>({ op: 'map', map });
  start = (map: string, force: Placement[], seed: number) =>
    this.call<{ state: State }>({ op: 'new', map, force, seed }).state;
  reach = (unit: number) => this.call<Reach[]>({ op: 'reach', unit });
  forecast = (unit: number, at: Cell) =>
    this.call<{ min: number; max: number; hp: number } | null>({ op: 'forecast', unit, at });
  step = (orders: Order[]) =>
    this.call<{ state: State; events: GameEvent[] }>({ op: 'step', orders });
}
