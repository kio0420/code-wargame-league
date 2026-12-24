import { GameMap } from "./map";
import { Paths } from "./paths";
import {
  Kind, Owner, Terrain, costOf, damage, maxFort, maxHp, moveCost, movePoints, power, rangeOf,
  sightOf, supplyCost,
} from "./rules";
import { Enemy, Info, Placement, Turn, Unit, Works } from "./state";
import { Writer } from "./wire";

/** 影響力傳到多遠。距離越遠越弱，到這個距離時歸零。 */
export const INFLUENCE_RANGE: i32 = 6;
const SUPPLY_RANGE: i32 = 20;

/**
 * 一回合的工作台：已知資訊、分析工具，以及下令。
 *
 * 每個單位先呼叫 begin，再用 attack、advance、move 等其中一個下令。
 * 先下令的友軍要停在哪裡，後面的單位尋路時會自動避開。
 *
 * 每格一個值的結果都用格子編號當索引，例如 field.visible()[cell]。
 */
export class Field {
  readonly map: GameMap;
  /** 目前看得到的敵軍所在的格子。 */
  readonly enemyCells: StaticArray<u8>;
  private known: Array<Works | null>;
  private settled: StaticArray<u8>;
  private undecided: StaticArray<u8>;
  private enterCache: Array<StaticArray<u8> | null> = [null, null, null, null, null];
  private count: i32 = 0;
  private orders: Writer = new Writer(4);
  private body: i32[] = [];

  constructor(readonly info: Info, readonly turn: Turn) {
    const map = info.map;
    this.map = map;
    this.enemyCells = new StaticArray<u8>(map.size);
    this.settled = new StaticArray<u8>(map.size);
    this.undecided = new StaticArray<u8>(map.size);
    this.known = new Array<Works | null>(map.size).fill(null);
    for (let i = 0; i < turn.works.length; i++) this.known[turn.works[i].cell] = turn.works[i];
    for (let i = 0; i < turn.enemies.length; i++) this.enemyCells[turn.enemies[i].cell] = 1;
    for (let i = 0; i < turn.units.length; i++) this.undecided[turn.units[i].cell] = 1;
  }

  /** 已知有橋。 */
  bridge(cell: i32): bool {
    const w = this.known[cell];
    return w != null && w.bridge;
  }

  /** 已知的工事等級。 */
  fort(cell: i32): i32 {
    const w = this.known[cell];
    return w != null ? w.fort : 0;
  }

  /** 以平均亂數估計 unit 攻擊 enemy 的傷害。 */
  hit(unit: Unit, enemy: Enemy): i32 {
    const terrain = this.map.terrainAt(enemy.cell);
    const weak = unit.cutTurns >= 2;
    return damage(unit.kind, unit.hp, weak, enemy.kind, terrain, this.fort(enemy.cell));
  }

  // ---- 尋路 ----

  /** 某兵種進入每一格的成本；255 代表不能進入。 */
  enter(kind: Kind): StaticArray<u8> {
    const cached = this.enterCache[kind];
    if (cached != null) return cached;
    const enter = new StaticArray<u8>(this.map.size);
    for (let i = 0; i < enter.length; i++) {
      enter[i] = <u8>moveCost(kind, this.map.terrainAt(i), this.bridge(i));
    }
    this.enterCache[kind] = enter;
    return enter;
  }

  /** 到全圖各處的路，避開敵軍與已決定停留的友軍。 */
  paths(unit: Unit): Paths { return this.search(unit, i32.MAX_VALUE / 2); }

  /** 同 paths，但只找這回合走得到的格子，運算量少很多。 */
  reach(unit: Unit): Paths { return this.search(unit, movePoints(unit.kind)); }

  private search(unit: Unit, limit: i32): Paths {
    return new Paths(
      this.map, this.enter(unit.kind), [unit.cell], limit, this.enemyCells, this.settled,
    );
  }

  // ---- 分析 ----

  /** 目前看得到的格子（1 或 0）。 */
  visible(): StaticArray<u8> {
    const seen = new StaticArray<u8>(this.map.size);
    for (let i = 0; i < this.turn.units.length; i++) {
      const unit = this.turn.units[i];
      const near = this.within(unit.cell, sightOf(unit.kind));
      for (let k = 0; k < near.length; k++) seen[near[k]] = 1;
    }
    return seen;
  }

  /** 與 center 相距不超過 radius 的所有格子。 */
  within(center: i32, radius: i32): i32[] {
    const map = this.map, col = map.col(center), row = map.row(center);
    const cells: i32[] = [];
    for (let r = max(row - radius, 0); r <= min(row + radius, map.height - 1); r++) {
      for (let c = max(col - radius, 0); c <= min(col + radius, map.width - 1); c++) {
        const cell = r * map.width + c;
        if (map.distance(center, cell) <= radius) cells.push(cell);
      }
    }
    return cells;
  }

  /** 己方影響力：每個單位的戰力，隨距離遞減後相加。 */
  ownInfluence(): StaticArray<i32> {
    const grid = new StaticArray<i32>(this.map.size);
    const units = this.turn.units;
    for (let i = 0; i < units.length; i++) {
      this.addInfluence(grid, units[i].cell, power(units[i].kind, units[i].hp));
    }
    return grid;
  }

  /** 看得到的敵軍的影響力。 */
  enemyInfluence(): StaticArray<i32> {
    const grid = new StaticArray<i32>(this.map.size);
    const enemies = this.turn.enemies;
    for (let i = 0; i < enemies.length; i++) {
      this.addInfluence(grid, enemies[i].cell, power(enemies[i].kind, enemies[i].hp));
    }
    return grid;
  }

  /** 在 grid 加上一個來源，例如你記得的敵軍。 */
  addInfluence(grid: StaticArray<i32>, at: i32, strength: i32): void {
    const near = this.within(at, INFLUENCE_RANGE - 1);
    for (let i = 0; i < near.length; i++) {
      const far = this.map.distance(at, near[i]);
      grid[near[i]] += strength * (INFLUENCE_RANGE - far) / INFLUENCE_RANGE;
    }
  }

  /** 依已知資訊估計己方的補給範圍。迷霧中的敵軍可能讓實際範圍更小。 */
  ownSupply(): StaticArray<u8> { return this.supply(Owner.Own, this.enemyCells); }

  /** 依已知資訊估計敵方的補給範圍；blockers 是假設我方占住的格子。 */
  enemySupply(blockers: i32[]): StaticArray<u8> {
    const blocked = new StaticArray<u8>(this.map.size);
    for (let i = 0; i < blockers.length; i++) blocked[blockers[i]] = 1;
    return this.supply(Owner.Enemy, blocked);
  }

  private supply(owner: Owner, blocked: StaticArray<u8>): StaticArray<u8> {
    const map = this.map;
    const enter = new StaticArray<u8>(map.size);
    for (let i = 0; i < enter.length; i++) {
      enter[i] = <u8>supplyCost(map.terrainAt(i), this.bridge(i));
    }
    const sources: i32[] = [];
    for (let i = 0; i < this.turn.cities.length; i++) {
      const city = this.turn.cities[i];
      if (city.owner == owner && blocked[city.cell] == 0) sources.push(city.cell);
    }
    const paths = new Paths(map, enter, sources, SUPPLY_RANGE, blocked);
    const area = new StaticArray<u8>(map.size);
    for (let i = 0; i < area.length; i++) area[i] = paths.cost(i) >= 0 ? 1 : 0;
    return area;
  }

  // ---- 下令 ----

  /** 開始替 unit 決定，它原本的格子因此可能空出來。 */
  begin(unit: Unit): void { this.undecided[unit.cell] = 0; }

  /** 這回合能不能停在 cell，不會和友軍相撞。 */
  free(cell: i32): bool { return this.settled[cell] == 0 && this.undecided[cell] == 0; }

  hold(unit: Unit): void { this.give(unit, 0, unit.cell, []); }

  /** path 是不含起點的每一步。 */
  move(unit: Unit, path: i32[]): void {
    this.give(unit, 1, path.length > 0 ? path[path.length - 1] : unit.cell, path);
  }

  attackCell(unit: Unit, cell: i32): void { this.give(unit, 2, unit.cell, [cell]); }
  fortify(unit: Unit): void { this.give(unit, 3, unit.cell, []); }
  buildBridge(unit: Unit, cell: i32): void { this.give(unit, 4, unit.cell, [cell]); }

  /** 射程內最值得打的敵軍：能消滅的優先，其次是造成的損失最多。沒有時是 null。 */
  bestTarget(unit: Unit): Enemy | null {
    let best: Enemy | null = null;
    let bestScore = -1;
    for (let i = 0; i < this.turn.enemies.length; i++) {
      const enemy = this.turn.enemies[i];
      if (this.map.distance(unit.cell, enemy.cell) > rangeOf(unit.kind)) continue;
      const hit = min(this.hit(unit, enemy), enemy.hp);
      let score = hit * costOf(enemy.kind) / maxHp(enemy.kind);
      if (hit == enemy.hp) score += 10000;
      if (enemy.cell == this.info.home) score += 100000;
      if (score > bestScore
        || (best != null && score == bestScore && this.map.before(best.cell, enemy.cell))) {
        best = enemy;
        bestScore = score;
      }
    }
    return best;
  }

  /** 射程內有敵軍就攻擊，並回傳 true。 */
  attack(unit: Unit): bool {
    const target = this.bestTarget(unit);
    if (target == null) return false;
    this.attackCell(unit, target.cell);
    return true;
  }

  /**
   * 往 goal 前進，只走這回合走得到、而且不會撞上友軍的部分。
   * 已經到達或動不了時，改為築工事。
   */
  advance(unit: Unit, paths: Paths, goal: i32): void {
    const end = paths.approach(goal);
    let path: i32[] = [];
    if (end >= 0) path = paths.to(end);
    while (path.length > 0) {
      const last = path[path.length - 1];
      if (paths.cost(last) <= movePoints(unit.kind) && this.free(last)) break;
      path.pop();
    }
    if (path.length > 0) this.move(unit, path);
    else this.digIn(unit);
  }

  /** 築工事；已經到達上限時待命。 */
  digIn(unit: Unit): void {
    const cell = unit.cell;
    const can = this.fort(cell) < maxFort(unit.kind) && this.map.terrainAt(cell) != Terrain.River;
    if (can) this.fortify(unit);
    else this.hold(unit);
  }

  private give(unit: Unit, code: i32, stop: i32, cells: i32[]): void {
    this.settled[stop] = 1;
    this.undecided[unit.cell] = 0;
    this.count++;
    this.body.push(unit.id);
    this.body.push(code);
    this.body.push(cells.length);
    for (let i = 0; i < cells.length; i++) this.body.push(cells[i]);
  }

  /** SDK 內部使用：編碼所有命令。turned 代表座標要轉回平台的方向。 */
  encode(turned: bool): Uint8Array {
    const map = this.map, body = this.body, out = this.orders;
    out.u16(this.count);
    for (let i = 0; i < body.length;) {
      const code = body[i + 1], cells = body[i + 2];
      out.u16(body[i]);
      out.u8(code);
      if (code == 1) out.u8(cells);
      i += 3;
      for (const end = i + cells; i < end; i++) {
        const cell = turned ? map.size - 1 - body[i] : body[i];
        out.u8(map.col(cell));
        out.u8(map.row(cell));
      }
    }
    return out.finish();
  }
}

/** 可部署的格子，依離總部的遠近排列；同距離時靠近敵方的優先。 */
export function deployZone(info: Info): i32[] {
  const map = info.map, zone: i32[] = [];
  for (let cell = 0; cell < map.size; cell++) {
    if (map.distance(cell, info.home) > info.deployRadius) continue;
    if (map.terrainAt(cell) == Terrain.River) continue;
    // 插入排序；部署區最多 37 格。
    let i = zone.length;
    zone.push(cell);
    while (i > 0 && closer(info, cell, zone[i - 1])) {
      zone[i] = zone[i - 1];
      i--;
    }
    zone[i] = cell;
  }
  return zone;
}

function closer(info: Info, a: i32, b: i32): bool {
  const map = info.map;
  const home = map.distance(a, info.home) - map.distance(b, info.home);
  if (home != 0) return home < 0;
  const enemy = map.distance(a, info.enemyHome) - map.distance(b, info.enemyHome);
  return enemy != 0 ? enemy < 0 : map.before(a, b);
}

/** 依兵種清單部署：第一個單位放在總部，其餘依序往外排。超出預算的部分會捨去。 */
export function deployForce(info: Info, force: Kind[]): Placement[] {
  const zone = deployZone(info), placed: Placement[] = [];
  let left = info.budget;
  for (let i = 0; i < min(force.length, zone.length); i++) {
    left -= costOf(force[i]);
    if (left < 0) break;
    placed.push(new Placement(force[i], zone[i]));
  }
  return placed;
}

/** 最靠近 to 的單位排前面。讓前面的人先下令，後面的才知道路空出來了沒有。 */
export function frontFirst(turn: Turn, map: GameMap, to: i32): Unit[] {
  const units = turn.units.slice();
  for (let n = 1; n < units.length; n++) {
    const unit = units[n];
    let i = n;
    while (i > 0 && map.distance(unit.cell, to) < map.distance(units[i - 1].cell, to)) {
      units[i] = units[i - 1];
      i--;
    }
    units[i] = unit;
  }
  return units;
}
