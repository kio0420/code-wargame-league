/** 兵種、地形與傷害，數值見 docs/RULES.md。改變規則時必須和 crates/game-core 一起修改。 */

export enum Kind {
  Infantry = 0,
  Armor = 1,
  Artillery = 2,
  Recon = 3,
  Engineer = 4,
}

export enum Terrain {
  Plain = 0,
  Forest = 1,
  Mountain = 2,
  River = 3,
  Road = 4,
  City = 5,
}

/** 控制者。 */
export enum Owner {
  None = 0,
  Own = 1,
  Enemy = 2,
}

/** 不能進入的格子的移動成本。 */
export const WALL: i32 = 255;

const MAX_HP: StaticArray<i32> = [100, 120, 70, 60, 80];
const ATTACK: StaticArray<i32> = [24, 40, 36, 14, 14];
const DEFENSE: StaticArray<i32> = [28, 24, 10, 12, 20];
const MOVE_POINTS: StaticArray<i32> = [9, 15, 6, 21, 9];
const SIGHT: StaticArray<i32> = [3, 3, 2, 6, 2];
const RANGE: StaticArray<i32> = [1, 1, 3, 1, 1];
const COST: StaticArray<i32> = [110, 160, 200, 60, 80];

export function maxHp(kind: Kind): i32 { return MAX_HP[kind]; }
export function attackOf(kind: Kind): i32 { return ATTACK[kind]; }
export function defenseOf(kind: Kind): i32 { return DEFENSE[kind]; }
/** 每回合的移動點數：平原每格 3 點，道路每格 2 點。 */
export function movePoints(kind: Kind): i32 { return MOVE_POINTS[kind]; }
export function sightOf(kind: Kind): i32 { return SIGHT[kind]; }
export function rangeOf(kind: Kind): i32 { return RANGE[kind]; }
/** 編組花費，也是被消滅時對方得到的分數。 */
export function costOf(kind: Kind): i32 { return COST[kind]; }
/** 最多能把工事築到幾級。 */
export function maxFort(kind: Kind): i32 { return kind == Kind.Engineer ? 2 : 1; }

/** 進入地形所需的移動點數；WALL 代表不能進入。 */
export function moveCost(kind: Kind, terrain: Terrain, bridge: bool): i32 {
  const foot = kind == Kind.Infantry || kind == Kind.Engineer;
  switch (terrain) {
    case Terrain.Road: return 2;
    case Terrain.Forest: return foot ? 4 : 6;
    case Terrain.Mountain:
      if (kind == Kind.Armor) return 12;
      return kind == Kind.Recon ? 9 : 6;
    case Terrain.River: return bridge ? 3 : WALL;
    default: return 3;
  }
}

/** 補給線進入地形的成本；WALL 代表不能通過。 */
export function supplyCost(terrain: Terrain, bridge: bool): i32 {
  switch (terrain) {
    case Terrain.Road: return 1;
    case Terrain.Forest: return 3;
    case Terrain.Mountain: return 4;
    case Terrain.River: return bridge ? 2 : WALL;
    default: return 2;
  }
}

/** 防守時的地形加成（百分比）。 */
export function terrainGuard(kind: Kind, terrain: Terrain): i32 {
  if (terrain == Terrain.River) return 80; // 站在橋上
  if (kind == Kind.Infantry) {
    if (terrain == Terrain.Forest) return 140;
    return terrain == Terrain.Mountain || terrain == Terrain.City ? 160 : 100;
  }
  if (kind == Kind.Armor) {
    if (terrain == Terrain.Plain || terrain == Terrain.Road) return 115;
    return terrain == Terrain.City ? 120 : 100;
  }
  if (terrain == Terrain.Forest) return 115;
  if (terrain == Terrain.Mountain) return 130;
  return terrain == Terrain.City ? 120 : 100;
}

/** 以平均亂數估計一次攻擊的傷害。weakened 代表攻擊方已斷補給 2 回合以上。 */
export function damage(
  attacker: Kind, hp: i32, weakened: bool,
  defender: Kind, terrain: Terrain, fort: i32,
): i32 {
  const percent: u64 = weakened ? 70 : 100;
  const top: u64 = <u64>attackOf(attacker) * <u64>hp * percent * 60 * 100 * 100 * 1000;
  const guard: u64 = <u64>defenseOf(defender) * <u64>terrainGuard(defender, terrain)
    * <u64>(100 + fort * 25) + 30 * 100 * 100;
  const bottom: u64 = <u64>maxHp(attacker) * guard * 100 * 1000;
  return max(<i32>(top / bottom), 1);
}

/** 單位的戰力：攻擊力 × 100，依剩餘生命折減。 */
export function power(kind: Kind, hp: i32): i32 {
  return attackOf(kind) * hp * 100 / maxHp(kind);
}
