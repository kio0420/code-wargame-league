import { GameMap } from "./map";
import { Kind, Owner } from "./rules";

/** 開局後不變的資訊。 */
export class Info {
  constructor(
    readonly map: GameMap,
    readonly home: i32,
    readonly enemyHome: i32,
    readonly budget: i32,
    readonly deployRadius: i32,
    readonly maxTurns: i32,
    /** 這場專用的隨機種子；每回合另有 Turn.seed。 */
    readonly seed: u64,
  ) {}
}

/** 部署一個單位。編號就是它在清單中的順序。 */
export class Placement {
  constructor(readonly kind: Kind, public cell: i32) {}
}

/** 己方單位。 */
export class Unit {
  constructor(
    readonly id: i32,
    readonly kind: Kind,
    readonly cell: i32,
    readonly hp: i32,
    /** 連續斷補給的回合數。 */
    readonly cutTurns: i32,
    /** 上一回合的移動是否被擋。 */
    readonly blocked: bool,
  ) {}
}

/** 目前看得到的敵軍。 */
export class Enemy {
  constructor(readonly id: i32, readonly kind: Kind, readonly cell: i32, readonly hp: i32) {}
}

/** 城市，包括總部。看不到時，owner 是最後一次看到的控制者。 */
export class City {
  constructor(readonly cell: i32, readonly owner: Owner, readonly visible: bool) {}
}

/** 看過的工事與橋。 */
export class Works {
  constructor(
    readonly cell: i32, readonly fort: i32, readonly bridge: bool, readonly visible: bool,
  ) {}
}

/** 每回合收到的資訊。 */
export class Turn {
  constructor(
    /** 即將下令的回合，從 1 開始。 */
    readonly number: i32,
    readonly seed: u64,
    readonly ownScore: i32,
    readonly enemyScore: i32,
    readonly units: Unit[],
    readonly enemies: Enemy[],
    readonly cities: City[],
    readonly works: Works[],
  ) {}
}
