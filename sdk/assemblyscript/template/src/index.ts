/** 我的指揮官。改完後在聯賽資料夾執行 `cargo wargame build <名字>`。 */
import {
  Commander, Field, Info, Kind, Owner, Placement, deployForce, frontFirst, register,
} from "../../../sdk/assemblyscript";
export { alloc, init, turn } from "../../../sdk/assemblyscript";

/** 需要記住的事可以放在欄位裡，整場都會保留。 */
class MyBot extends Commander {
  deploy(info: Info): Placement[] {
    // 兵種清單，總花費不能超過 1200。第一個單位會放在總部。
    // 可以試試：多一點裝甲、加入砲兵，或全部都是步兵。
    return deployForce(info, [
      Kind.Infantry,
      Kind.Armor,
      Kind.Armor,
      Kind.Recon,
      Kind.Infantry,
      Kind.Infantry,
      Kind.Artillery,
      Kind.Infantry,
      Kind.Infantry,
    ]);
  }

  turn(field: Field): void {
    const info = field.info, map = field.map, cities = field.turn.cities;
    const claimed: i32[] = [];
    const units = frontFirst(field.turn, map, info.enemyHome);
    for (let i = 0; i < units.length; i++) {
      const unit = units[i];
      field.begin(unit);
      // 射程內有敵軍就打。
      if (field.attack(unit)) continue;

      const paths = field.paths(unit);
      // 0 號單位守總部，其他人去最近的、還沒有人負責的城市；都有人了就進攻總部。
      let goal = unit.id == 0 ? info.home : info.enemyHome;
      if (unit.id != 0) {
        let nearest = i32.MAX_VALUE;
        for (let k = 0; k < cities.length; k++) {
          const city = cities[k];
          if (city.owner == Owner.Own || claimed.includes(city.cell)) continue;
          const stop = paths.approach(city.cell);
          if (stop < 0) continue;
          const cost = paths.cost(stop);
          if (cost < nearest || (cost == nearest && map.before(city.cell, goal))) {
            nearest = cost;
            goal = city.cell;
          }
        }
      }
      claimed.push(goal);
      field.advance(unit, paths, goal);
    }
  }
}

register(new MyBot());
