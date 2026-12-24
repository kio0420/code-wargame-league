import { fromHex, toHex } from './hex-text';
import wasmUrl from '../../../target/wasm32-unknown-unknown/web/game_wasm.wasm?url';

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

/** 看不到補給與受阻狀態的敵軍。全知視角會有完整資料。 */
export type Enemy = Pick<Unit, 'id' | 'kind' | 'hp' | 'at'> & Partial<Unit>;

export interface State {
  turn: number;
  scores: [number, number];
  /** 紅軍。藍軍視角只有看得到的單位。 */
  units: Unit[];
  /** 藍軍。 */
  enemies: Enemy[];
  cities: { at: Cell; owner: Side | null; visible: boolean }[];
  works: { at: Cell; fort: number; bridge: boolean }[];
  visible: Cell[];
  /** 依紅、藍排列；不知道的一方是空的。 */
  supply: [Cell[], Cell[]];
  outcome: { winner: Side | null; by: 'headquarters' | 'score' | 'draw' } | null;
  hash: string;
}

export interface UnitName {
  side: Side;
  id: number;
  kind: Kind;
}

export type GameEvent =
  | { type: 'invalid'; unit: UnitName | null; reason: string }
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

export type View = 'all' | Side;
type Areas = [Cell[], Cell[]];

export interface Frame {
  state: State;
  /** 這一回合發生的事。 */
  events: GameEvent[];
  overlays: { sight: Areas; threat: Areas; control: Areas };
}

export type Forfeit =
  | 'out_of_fuel'
  | 'crashed'
  | 'stack_overflow'
  | 'too_much_memory'
  | 'bad_output'
  | 'bad_deployment';

export interface ReplayInfo {
  id: string;
  map: string;
  info: MapInfo;
  seed: string;
  /** 索引 0 是開局。 */
  turns: { scores: [number, number]; lost: [number, number]; captured: number }[];
  forfeits: [Forfeit | null, Forfeit | null];
  winner: Side | null;
  outcome: State['outcome'];
  report: Report;
}

/** 計算方式見 docs/REPORT.md。 */
export interface Report {
  headline: string;
  /** 第 from 回合結束後，到第 to 回合結束為止。 */
  moments: { from: number; to: number; text: string }[];
  /** 每回合結束後的優勢，正數是紅方領先。 */
  advantage: number[];
  /** 給作者的診斷，依紅、藍排列。 */
  diagnosis: [string[], string[]];
}

export interface LessonStart {
  map: MapInfo;
  state: State;
  /** 必須在幾回合內過關。 */
  turns: number;
}

export interface Step {
  state: State;
  events: GameEvent[];
  /** 只有教學課才有：過關、失敗，或還在進行。 */
  passed: boolean | null;
}

interface Exports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  call(ptr: number, len: number): bigint;
}

export class Engine {
  private readonly wasm: Exports;
  private constructor(private readonly module: WebAssembly.Module) {
    this.wasm = new WebAssembly.Instance(module).exports as Exports;
  }

  /** 另一份獨立的引擎，各自保留進行中的對戰。 */
  fork = () => new Engine(this.module);

  static async load(): Promise<Engine> {
    const embedded = (globalThis as { __ENGINE__?: string }).__ENGINE__;
    const bytes = embedded
      ? Uint8Array.from(atob(embedded), (c) => c.charCodeAt(0))
      : new Uint8Array(await (await fetch(wasmUrl)).arrayBuffer());
    return new Engine(await WebAssembly.compile(bytes));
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
  /** 指揮官的輸入與輸出都是十六進位文字。 */
  initInput = (map: string, seed: number, side: Side) => this.call<string>({ op: 'init_input', map, seed, side });
  turnInput = (side: Side) => this.call<string>({ op: 'turn_input', side });
  start = (map: string, force: Placement[] | string, seed: number, enemy: string) =>
    this.call<{ state: State }>({ op: 'new', map, force, seed, enemy }).state;
  lesson = (number: number) => this.call<LessonStart>({ op: 'lesson', number });
  saveReplay = () => fromHex(this.call<string>({ op: 'save_replay' }));
  reach = (unit: number) => this.call<Reach[]>({ op: 'reach', unit });
  forecast = (unit: number, at: Cell) =>
    this.call<{ min: number; max: number; hp: number } | null>({ op: 'forecast', unit, at });
  openReplay = (file: Uint8Array, maps: { id: string; map: string }[]) =>
    this.call<ReplayInfo>({
      op: 'open_replay',
      file: toHex(file),
      maps,
    });
  frame = (turn: number, view: View) => this.call<Frame>({ op: 'frame', turn, view });
  step = (orders: Order[] | string, enemy?: string) => this.call<Step>({ op: 'step', orders, enemy });
}
