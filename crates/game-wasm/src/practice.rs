//! 網頁試玩用的練習對手。只使用自己的 `Observation`，看不到迷霧中的資訊。
//!
//! 這不是 SPEC 第 4 節的內建對手；那五支會在 T06 以指揮官程式的形式加入。

use std::collections::{BTreeMap, BTreeSet};

use game_core::*;

use crate::path::Paths;

/// 剛好用掉 1190 預算。第一個單位負責守總部。
pub const FORCE: [Kind; 10] = [
    Kind::Infantry,
    Kind::Armor,
    Kind::Armor,
    Kind::Recon,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Artillery,
    Kind::Engineer,
    Kind::Infantry,
    Kind::Infantry,
];

/// 敵軍離總部這麼近時，附近的單位回防。
const ALARM: u32 = 4;
const DEFEND: u32 = 8;
/// 主動接近這個距離內看得到的敵軍。
const CHASE: u32 = 5;

/// 可部署的格子，依離總部的遠近排列；同距離時靠近敵方的優先。
pub fn deploy_zone(map: &Map, side: Side) -> Vec<Hex> {
    let (home, enemy) = (map.hq(side), map.hq(side.enemy()));
    let mut zone: Vec<Hex> = (0..map.height())
        .flat_map(|r| (0..map.width()).map(move |c| Hex::from_offset(c, r)))
        .filter(|&h| h.distance(home) <= DEPLOY_RADIUS)
        .filter(|&h| map.terrain(h) != Some(Terrain::River))
        .collect();
    zone.sort_by_key(|&h| (h.distance(home), h.distance(enemy)));
    zone
}

pub fn deploy(map: &Map, side: Side) -> Vec<Placement> {
    let mirrored = side == Side::Blue && map.is_symmetric();
    let planner = if mirrored { Side::Red } else { side };
    FORCE
        .into_iter()
        .zip(deploy_zone(map, planner))
        .map(|(kind, pos)| {
            let pos = if mirrored { rotate(map, pos) } else { pos };
            Placement { kind, pos }
        })
        .collect()
}

/// 對稱地圖旋轉 180 度後的位置。
fn rotate(map: &Map, h: Hex) -> Hex {
    let (a, b) = (map.hq(Side::Red), map.hq(Side::Blue));
    Hex {
        q: a.q + b.q - h.q,
        r: a.r + b.r - h.r,
    }
}

/// 同分時的選擇會偏向某個方向。對稱地圖上，藍方先轉成紅方的視角再思考，
/// 雙方才會做出完全對應的決定。
pub fn orders(map: &Map, side: Side, view: &Observation) -> Vec<Order> {
    if side == Side::Red || !map.is_symmetric() {
        return plan(map, side, view);
    }
    let turn = |h: &mut Hex| *h = rotate(map, *h);
    let mut view = view.clone();
    view.units.iter_mut().for_each(|u| turn(&mut u.pos));
    view.enemies.iter_mut().for_each(|e| turn(&mut e.pos));
    view.works.iter_mut().for_each(|w| turn(&mut w.pos));
    for c in &mut view.cities {
        turn(&mut c.pos);
        c.last_known_owner = c.last_known_owner.map(Side::enemy);
    }
    let mut orders = plan(map, Side::Red, &view);
    for o in &mut orders {
        match &mut o.command {
            Command::Move(path) => path.iter_mut().for_each(turn),
            Command::Attack(at) | Command::BuildBridge(at) => turn(at),
            Command::Hold | Command::Fortify => {}
        }
    }
    orders
}

fn plan(map: &Map, side: Side, view: &Observation) -> Vec<Order> {
    let home = map.hq(side);
    let bridges: BTreeSet<Hex> = view
        .works
        .iter()
        .filter(|w| w.last_known.bridge)
        .map(|w| w.pos)
        .collect();
    let forts: BTreeMap<Hex, u8> = view
        .works
        .iter()
        .map(|w| (w.pos, w.last_known.fort))
        .collect();
    let enemies: BTreeSet<Hex> = view.enemies.iter().map(|e| e.pos).collect();
    let intruder = view
        .enemies
        .iter()
        .filter(|e| e.pos.distance(home) <= ALARM)
        .min_by_key(|e| (e.pos.distance(home), e.pos))
        .map(|e| e.pos);

    let mut orders = Vec::new();
    // 從最靠近敵方總部的單位開始決定，後方單位才知道前面的人走了沒有。
    let mut units: Vec<&Unit> = view.units.iter().collect();
    units.sort_by_key(|u| (u.pos.distance(map.hq(side.enemy())), u.id));
    // 已決定停留或抵達的格子，以及還沒決定的單位所在的格子。
    let mut settled: BTreeSet<Hex> = BTreeSet::new();
    let mut undecided: BTreeSet<Hex> = units.iter().map(|u| u.pos).collect();
    let mut claimed: BTreeSet<Hex> = BTreeSet::new();
    for u in units {
        undecided.remove(&u.pos);
        let mut give = |command| {
            orders.push(Order {
                unit: u.id,
                command,
            })
        };
        let target = view
            .enemies
            .iter()
            .filter(|e| e.pos.distance(u.pos) <= u.kind.range())
            .min_by_key(|e| (e.pos != home, e.hp, e.pos));
        if let Some(target) = target {
            give(Command::Attack(target.pos));
            settled.insert(u.pos);
            continue;
        }
        let paths = Paths::search(
            map,
            u.kind,
            u.pos,
            u32::MAX,
            |h| bridges.contains(&h),
            |h| enemies.contains(&h) || settled.contains(&h),
        );
        let nearest = |cells: &mut dyn Iterator<Item = Hex>| {
            cells
                .filter_map(|h| approach(&paths, h).map(|(cost, _)| (cost, h)))
                .min()
                .map(|(_, h)| h)
        };
        let mut owned = view
            .cities
            .iter()
            .filter(|c| c.last_known_owner == Some(side) && !enemies.contains(&c.pos))
            .map(|c| c.pos);
        let guard = u.id == 0;
        let fights = !matches!(u.kind, Kind::Recon | Kind::Engineer);
        let goal = if guard {
            Some(home)
        } else if u.cut_turns > 0 {
            nearest(&mut owned)
        } else if let Some(i) = intruder.filter(|_| u.pos.distance(home) <= DEFEND) {
            Some(i)
        } else {
            let prey = view
                .enemies
                .iter()
                .map(|e| e.pos)
                .filter(|p| fights && p.distance(u.pos) <= CHASE);
            let open = view
                .cities
                .iter()
                .filter(|c| c.last_known_owner != Some(side) && c.pos != map.hq(side.enemy()))
                .map(|c| c.pos)
                .filter(|c| !claimed.contains(c));
            nearest(&mut prey.into_iter())
                .or_else(|| nearest(&mut open.into_iter()))
                .or(Some(map.hq(side.enemy())))
        };
        if let Some(goal) = goal {
            claimed.insert(goal);
        }
        let mut path = goal
            .and_then(|g| approach(&paths, g))
            .map_or(Vec::new(), |(_, end)| paths.to(end));
        // 只走這回合走得到、而且沒有友軍可能停留的部分。
        while path
            .last()
            .is_some_and(|h| paths.cost(*h) > Some(u.kind.move_points()) || undecided.contains(h))
        {
            path.pop();
        }
        if let Some(&stop) = path.last() {
            settled.insert(stop);
            give(Command::Move(path));
            continue;
        }
        settled.insert(u.pos);
        let level = forts.get(&u.pos).copied().unwrap_or(0);
        if goal == Some(u.pos) && level < u.kind.max_fort() {
            give(Command::Fortify);
        }
    }
    orders
}

/// 目標格被敵軍占著時，改為走到旁邊。
fn approach(paths: &Paths, goal: Hex) -> Option<(u32, Hex)> {
    if let Some(cost) = paths.cost(goal) {
        return Some((cost, goal));
    }
    DIRECTIONS
        .iter()
        .map(|&(dq, dr)| Hex {
            q: goal.q + dq,
            r: goal.r + dr,
        })
        .filter_map(|h| paths.cost(h).map(|c| (c, h)))
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 對手什麼都不做時，練習對手必須攻得下總部，不能塞在路上。
    #[test]
    fn beats_a_passive_opponent() {
        for text in [
            include_str!("../../../maps/valley.txt"),
            include_str!("../../../maps/crossing.txt"),
        ] {
            for side in Side::ALL {
                let map = Map::parse(text).unwrap();
                let forces = Side::ALL.map(|s| deploy(&map, s));
                let mut game = Game::new(map, [&forces[0], &forces[1]], 3).unwrap();
                while game.outcome().is_none() {
                    let mut o = [vec![], vec![]];
                    o[side.index()] = orders(game.map(), side, &game.observe(side));
                    let events = game.step([&o[0], &o[1]]).unwrap();
                    assert!(
                        !events
                            .iter()
                            .any(|e| matches!(e, Event::InvalidOrder { .. }))
                    );
                }
                let won = Some(Outcome::Headquarters(side));
                assert_eq!(game.outcome(), won);
            }
        }
    }
}
