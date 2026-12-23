import { GameMap } from "./map";
import { WALL } from "./rules";

const FAR: i32 = i32.MAX_VALUE;

/** 從一格出發，到各格的最低成本。 */
export class Paths {
  private costs: StaticArray<i32>;
  private from: StaticArray<i32>;

  /**
   * enter 是進入每一格的成本（每步 1 到 15，WALL 代表不能進入），
   * closed 與 alsoClosed 中不是 0 的格子也不會進入。
   */
  constructor(
    private map: GameMap,
    enter: StaticArray<u8>,
    starts: i32[],
    limit: i32,
    closed: StaticArray<u8> | null = null,
    alsoClosed: StaticArray<u8> | null = null,
  ) {
    const size = map.size, width = map.width, height = map.height;
    const costs = new StaticArray<i32>(size);
    const from = new StaticArray<i32>(size);
    costs.fill(FAR);
    this.costs = costs;
    this.from = from;
    // 每步成本很小，用 16 個輪流使用的桶子就是最短路徑。
    const buckets = new Array<Array<i32>>(16);
    for (let i = 0; i < 16; i++) buckets[i] = [];
    let waiting = 0;
    for (let i = 0; i < starts.length; i++) {
      const start = starts[i];
      if (costs[start] == 0) continue;
      costs[start] = 0;
      from[start] = -1;
      buckets[0].push(start);
      waiting++;
    }
    for (let spent = 0; waiting > 0; spent++) {
      const bucket = buckets[spent & 15];
      const count = bucket.length;
      waiting -= count;
      for (let k = 0; k < count; k++) {
        const at = unchecked(bucket[k]);
        if (unchecked(costs[at]) < spent) continue;
        const row = at / width, col = at - row * width, shift = row & 1;
        // 順序和 Rust SDK 相同，成本一樣時才會選出同一條路。
        for (let d = 0; d < 6; d++) {
          let c = col, r = row;
          if (d == 0) c++;
          else if (d == 3) c--;
          else {
            r += d < 3 ? -1 : 1;
            c += shift - (d == 2 || d == 4 ? 1 : 0);
          }
          if (<u32>c >= <u32>width || <u32>r >= <u32>height) continue;
          const next = r * width + c;
          const step = <i32>unchecked(enter[next]);
          if (step == WALL) continue;
          const total = spent + step;
          if (total >= unchecked(costs[next]) || total > limit) continue;
          if (closed != null && unchecked(closed[next]) != 0) continue;
          if (alsoClosed != null && unchecked(alsoClosed[next]) != 0) continue;
          unchecked(costs[next] = total);
          unchecked(from[next] = at);
          buckets[total & 15].push(next);
          waiting++;
        }
      }
      bucket.length = 0;
    }
  }

  /** 到不了時是 -1。 */
  cost(to: i32): i32 {
    const c = this.costs[to];
    return c == FAR ? -1 : c;
  }

  /** 不含起點的完整路徑；到不了時是空的。 */
  to(to: i32): i32[] {
    const path: i32[] = [];
    if (this.costs[to] == FAR) return path;
    for (let at = to; this.from[at] >= 0; at = this.from[at]) path.push(at);
    return path.reverse();
  }

  /** 走到 goal 時該停在哪一格：goal 不能進入時是旁邊最近的格子，都到不了時是 -1。 */
  approach(goal: i32): i32 {
    if (this.costs[goal] != FAR) return goal;
    let best = -1;
    const near = this.map.neighbors(goal);
    for (let i = 0; i < near.length; i++) {
      const cell = near[i], cost = this.costs[cell];
      if (cost == FAR) continue;
      if (best < 0 || cost < this.costs[best]
        || (cost == this.costs[best] && this.map.before(cell, best))) best = cell;
    }
    return best;
  }
}
