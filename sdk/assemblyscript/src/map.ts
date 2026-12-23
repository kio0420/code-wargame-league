import { Terrain } from "./rules";

/**
 * 地圖。每一格用一個編號表示：由左到右、由上到下，從 0 開始。
 * 「沒有這一格」一律用 -1 表示。
 */
export class GameMap {
  constructor(
    readonly width: i32,
    readonly height: i32,
    /** 每一格的 Terrain。 */
    readonly terrain: StaticArray<u8>,
  ) {}

  get size(): i32 { return this.width * this.height; }
  col(cell: i32): i32 { return cell % this.width; }
  row(cell: i32): i32 { return cell / this.width; }

  /** 由欄、列取得編號；地圖外是 -1。 */
  cell(col: i32, row: i32): i32 {
    if (col < 0 || row < 0 || col >= this.width || row >= this.height) return -1;
    return row * this.width + col;
  }

  terrainAt(cell: i32): Terrain { return <Terrain>this.terrain[cell]; }

  /** 兩格相距幾步，不考慮地形。 */
  distance(a: i32, b: i32): i32 {
    const dr = this.row(a) - this.row(b);
    const dq = this.axis(a) - this.axis(b);
    return (abs(dq) + abs(dr) + abs(dq + dr)) / 2;
  }

  /** 地圖內的相鄰格，最多 6 個。 */
  neighbors(cell: i32): i32[] {
    const col = this.col(cell), row = this.row(cell), shift = row & 1;
    const near: i32[] = [];
    this.push(near, col + 1, row);
    this.push(near, col + shift, row - 1);
    this.push(near, col - 1 + shift, row - 1);
    this.push(near, col - 1, row);
    this.push(near, col - 1 + shift, row + 1);
    this.push(near, col + shift, row + 1);
    return near;
  }

  /** 旋轉 180 度後地形是否相同。排名賽地圖一定符合。 */
  isSymmetric(home: i32, enemyHome: i32): bool {
    const last = this.size - 1;
    if (this.height % 2 != 0 || last - home != enemyHome) return false;
    for (let i = 0; i < this.size / 2; i++) {
      if (this.terrain[i] != this.terrain[last - i]) return false;
    }
    return true;
  }

  /** 同分時用來決定先後的固定順序，和 Rust SDK 相同。 */
  before(a: i32, b: i32): bool {
    const qa = this.axis(a), qb = this.axis(b);
    return qa != qb ? qa < qb : a < b;
  }

  private axis(cell: i32): i32 { return this.col(cell) - (this.row(cell) >> 1); }

  private push(list: i32[], col: i32, row: i32): void {
    const cell = this.cell(col, row);
    if (cell >= 0) list.push(cell);
  }
}
