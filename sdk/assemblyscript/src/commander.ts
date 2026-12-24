import { Field } from "./field";
import { GameMap } from "./map";
import { Kind, Owner } from "./rules";
import { City, Enemy, Info, Placement, Turn, Unit, Works } from "./state";
import { Reader, Writer } from "./wire";

/** 你的指揮官。同一場從頭到尾是同一個物件，可以用欄位記住歷史。 */
export abstract class Commander {
  /** 開局時呼叫一次，決定部署。 */
  abstract deploy(info: Info): Placement[];
  /** 每回合呼叫一次，用 field 下令。沒有命令的單位會待命。 */
  abstract turn(field: Field): void;
}

let commander: Commander | null = null;
let info: Info | null = null;
/**
 * 同分時的選擇難免偏向某個方向。在對稱地圖上，藍方先轉 180 度變成紅方的視角再思考，
 * 雙方才會做出完全對應的決定，不會有先後手偏差。
 */
let turned = false;
let input = new Uint8Array(0);
let output = new Uint8Array(0);

/** 登記要使用的指揮官。 */
export function register(value: Commander): void { commander = value; }

export function alloc(length: i32): usize {
  input = new Uint8Array(length);
  return input.dataStart;
}

export function init(_pointer: usize, _length: i32): u64 {
  const r = new Reader(input, 1);
  r.u32(); // 規則版本
  const blue = r.bool();
  const radius = r.u8(), maxTurns = r.u16(), budget = <i32>r.u32(), seed = r.u64();
  const homeCol = r.u8(), homeRow = r.u8(), enemyCol = r.u8(), enemyRow = r.u8();
  const width = r.u8(), height = r.u8();
  const terrain = new StaticArray<u8>(width * height);
  for (let i = 0; i < terrain.length; i++) terrain[i] = <u8>r.u8();
  const map = new GameMap(width, height, terrain);
  let home = map.cell(homeCol, homeRow), enemy = map.cell(enemyCol, enemyRow);
  turned = blue && map.isSymmetric(home, enemy);
  if (turned) {
    home = map.size - 1 - home;
    enemy = map.size - 1 - enemy;
  }
  const start = new Info(map, home, enemy, budget, radius, maxTurns, seed);
  info = start;

  const force = commander!.deploy(start);
  const w = new Writer(2);
  w.u16(force.length);
  for (let i = 0; i < force.length; i++) {
    const cell = turn180(map, force[i].cell);
    w.u8(force[i].kind);
    w.u8(map.col(cell));
    w.u8(map.row(cell));
  }
  return reply(w.finish());
}

export function turn(_pointer: usize, _length: i32): u64 {
  const start = info!, map = start.map;
  const r = new Reader(input, 3);
  const number = r.u16(), seed = r.u64(), own = <i32>r.u32(), enemy = <i32>r.u32();
  const units: Unit[] = [], enemies: Enemy[] = [], cities: City[] = [], works: Works[] = [];
  for (let n = r.u16(); n > 0; n--) {
    const id = r.u16(), kind = <Kind>r.u8(), at = cell(r, map), hp = r.u16(), cut = r.u16();
    units.push(new Unit(id, kind, at, hp, cut, r.bool()));
  }
  for (let n = r.u16(); n > 0; n--) {
    const id = r.u16(), kind = <Kind>r.u8(), at = cell(r, map);
    enemies.push(new Enemy(id, kind, at, r.u16()));
  }
  for (let n = r.u16(); n > 0; n--) {
    const at = cell(r, map), owner = <Owner>r.u8();
    cities.push(new City(at, owner, r.bool()));
  }
  for (let n = r.u16(); n > 0; n--) {
    const at = cell(r, map), fort = r.u8(), bridge = r.bool();
    works.push(new Works(at, fort, bridge, r.bool()));
  }
  // 平台依位置排序，旋轉後剛好相反。
  if (turned) {
    cities.reverse();
    works.reverse();
  }
  const field = new Field(start, new Turn(number, seed, own, enemy, units, enemies, cities, works));
  commander!.turn(field);
  return reply(field.encode(turned));
}

function cell(r: Reader, map: GameMap): i32 {
  const col = r.u8(), row = r.u8();
  return turn180(map, map.cell(col, row));
}

function turn180(map: GameMap, cell: i32): i32 {
  return turned ? map.size - 1 - cell : cell;
}

function reply(bytes: Uint8Array): u64 {
  output = bytes;
  return (<u64>output.dataStart << 32) | <u64>output.length;
}
