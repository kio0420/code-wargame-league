/**
 * 把 SDK 每個工具的結果濃縮成「命令」，和 sdk/rust/examples/conformance.rs 做同樣的事。
 * 兩者的對戰紀錄必須完全相同。
 */
import {
  Commander, Field, Info, Kind, Placement, Terrain, Unit, deployForce, frontFirst, register,
} from "../index";
export { alloc, init, turn } from "../index";

class Digest {
  value: u32 = 2166136261;

  add(v: u32): void { this.value = rotl<u32>((this.value ^ v) * 16777619, 5); }

  cell(field: Field, cell: i32): void {
    this.add(field.map.col(cell));
    this.add(field.map.row(cell));
  }

  bytes(field: Field, grid: StaticArray<u8>): void {
    for (let i = 0; i < grid.length; i++) { this.cell(field, i); this.add(grid[i]); }
  }

  ints(field: Field, grid: StaticArray<i32>): void {
    for (let i = 0; i < grid.length; i++) { this.cell(field, i); this.add(grid[i]); }
  }
}

class Conformance extends Commander {
  deploy(info: Info): Placement[] {
    return deployForce(info, [
      Kind.Infantry, Kind.Armor, Kind.Artillery, Kind.Recon, Kind.Engineer,
      Kind.Armor, Kind.Infantry, Kind.Recon, Kind.Infantry,
    ]);
  }

  turn(field: Field): void {
    const info = field.info, turn = field.turn, map = field.map;
    const digests: Digest[] = [];
    for (let i = 0; i < 7; i++) digests.push(new Digest());

    let d = digests[0];
    d.add(turn.number);
    d.add(<u32>turn.seed);
    d.add(<u32>(turn.seed >> 32));
    d.add(<u32>info.seed);
    d.add(turn.ownScore);
    d.add(turn.enemyScore);
    for (let i = 0; i < turn.cities.length; i++) {
      const c = turn.cities[i];
      d.cell(field, c.cell);
      d.add(c.owner);
      d.add(c.visible ? 1 : 0);
    }
    for (let i = 0; i < turn.works.length; i++) {
      const w = turn.works[i];
      d.cell(field, w.cell);
      d.add(w.fort);
      d.add(w.bridge ? 1 : 0);
    }
    digests[1].bytes(field, field.visible());
    digests[2].bytes(field, field.ownSupply());
    digests[3].bytes(field, field.enemySupply(turn.units.map<i32>((u: Unit): i32 => u.cell)));
    digests[4].ints(field, field.ownInfluence());
    digests[5].ints(field, field.enemyInfluence());
    d = digests[6];
    // 每回合輪流檢查一半的單位，運算量才不會超過上限。
    for (let i = turn.number & 1; i < turn.units.length; i += 2) {
      const unit = turn.units[i], paths = field.paths(unit);
      for (let c = 0; c < map.size; c++) {
        if (paths.cost(c) >= 0) { d.cell(field, c); d.add(paths.cost(c)); }
      }
      const end = paths.approach(info.enemyHome);
      if (end >= 0) {
        d.add(paths.cost(end));
        const path = paths.to(end);
        for (let k = 0; k < path.length; k++) d.cell(field, path[k]);
      }
      for (let k = 0; k < turn.enemies.length; k++) d.add(field.hit(unit, turn.enemies[k]));
    }

    const units = frontFirst(turn, map, info.enemyHome);
    for (let i = 0; i < units.length; i++) {
      const unit = units[i];
      field.begin(unit);
      if (turn.number % 4 == 0 && unit.id < digests.length) {
        
        field.move(unit, this.cells(field, digests[unit.id].value));
      } else if (this.river(field, unit) >= 0) {
        field.buildBridge(unit, this.river(field, unit));
      } else if (!field.attack(unit)) {
        field.advance(unit, field.paths(unit), info.enemyHome);
      }
    }
  }

  /** 工兵旁邊還沒有橋的河；沒有時是 -1。 */
  private river(field: Field, unit: Unit): i32 {
    if (unit.kind != Kind.Engineer) return -1;
    const near = field.map.neighbors(unit.cell);
    for (let i = 0; i < near.length; i++) {
      if (field.map.terrainAt(near[i]) == Terrain.River && !field.bridge(near[i])) return near[i];
    }
    return -1;
  }

  /** 每個位元組換成一個地圖內的格子編號，當成路徑傳出。 */
  private cells(field: Field, value: u32): i32[] {
    const cells: i32[] = [];
    for (let i = 0; i < 4; i++) cells.push((value >> (i * 8) & 255) % field.map.size);
    return cells;
  }
}

register(new Conformance());
