use bot_abi::Turn;
use game_core::{Command, EnemyView, Hex, Kind, Order, Placement, Strike, Terrain, Unit, damage};

use crate::{Info, Strategy, field::*, grid::*};

/// 斷糧：快速部隊繞到後方奪城、占住補給線，主力守住前線，等敵軍斷糧後再打。
pub struct Raider;

const FORCE: [Kind; 10] = [
    Kind::Infantry,
    Kind::Recon,
    Kind::Recon,
    Kind::Armor,
    Kind::Armor,
    Kind::Recon,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Infantry,
];

/// 考慮占住的格子數，避免計算量過大。
const CUTS: usize = 10;

impl Strategy for Raider {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        (Raider, deploy(info, &FORCE))
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut field = Field::new(info, turn);
        let mine = Some(info.me);
        let mut claimed: Vec<Hex> = vec![];
        let mut cuts = supply_cuts(&field);
        let supplied = field.enemy_supply(turn.units.iter().map(|u| u.pos));
        // 城市比對方多時，時間對自己有利：主力守住城市，不再冒險。
        let held = |side| turn.cities.iter().filter(|c| c.owner == Some(side)).count();
        let ahead = held(info.me) > held(info.me.enemy());
        for u in front_first(turn, info.enemy_home) {
            field.begin(u);
            if u.pos == info.enemy_home {
                field.dig_in(u);
                continue;
            }
            if let Some(at) = worthwhile(&field, u, &supplied, ahead) {
                field.give(u, Command::Attack(at));
                continue;
            }
            let paths = field.paths(u);
            let raids = matches!(u.kind, Kind::Recon | Kind::Armor);
            // 火力太強的地方不去，除非那裡就是總部。
            let brave = if raids { 0 } else { 1 };
            let closest = |cells: &mut dyn Iterator<Item = Hex>| {
                cells
                    .filter(|&h| h == info.home || danger(turn, h) <= brave)
                    .filter_map(|h| paths.approach(h).map(|(c, _)| (c + danger(turn, h) * 6, h)))
                    .min()
                    .map(|(_, h)| h)
            };
            let open = |c: Hex| !claimed.contains(&c);
            let mut cities = turn
                .cities
                .iter()
                .filter(|c| c.owner != mine)
                .map(|c| c.pos)
                .filter(|&c| open(c));
            let mut weak = turn.enemies.iter().map(|e| e.pos).filter(|&p| {
                supplied.get(p) == Some(false)
                    || p.distance(info.home) <= 5
                    || (!ahead && outnumbered(turn, p))
            });
            let goal = if u.id == 0 {
                Some(info.home)
            } else if raids {
                let city = closest(&mut cities);
                let cut = closest(&mut cuts.iter().copied().filter(|&c| open(c)));
                match u.kind {
                    Kind::Recon => cut.or(city),
                    _ => city.or(cut),
                }
            } else {
                let post = front_city(info, turn, &claimed).filter(|_| ahead);
                post.or_else(|| closest(&mut weak))
                    .or_else(|| closest(&mut cities))
            };
            // 裝甲沒有空城可奪時，加入圍攻落單的敵軍。
            let goal = match goal {
                None if u.kind == Kind::Armor => closest(&mut weak),
                found => found,
            };
            // 沒有好機會時，守住最靠前的城市。
            let goal = goal
                .or_else(|| front_city(info, turn, &claimed))
                .unwrap_or(info.home);
            claimed.push(goal);
            cuts.retain(|c| c.distance(goal) > 1);
            field.advance(u, &paths, goal);
        }
        field.finish()
    }
}

/// 值得攻擊的目標：斷糧的、威脅總部的、能消滅的，或交換划算的。
fn worthwhile(field: &Field, u: &Unit, supplied: &Grid<bool>, ahead: bool) -> Option<Hex> {
    let at = field.best_target(u)?;
    let e = field.turn.enemies.iter().find(|e| e.pos == at)?;
    let given = field.hit(u, e).min(e.hp);
    let strike = Strike {
        kind: e.kind,
        hp: e.hp,
        weakened: false,
    };
    let taken = damage(strike, field.cover(u.kind, u.pos), 1000).min(u.hp);
    let value = |hit: u32, kind: Kind| hit * kind.cost() / kind.max_hp();
    let good = supplied.get(at) == Some(false)
        || at.distance(field.info.home) <= 3
        || (!ahead && outnumbered(field.turn, at))
        || field.terrain(u.pos) == Terrain::City
        || given == e.hp
        || value(given, e.kind) >= value(taken, u.kind);
    good.then_some(at)
}

/// 位於 `at` 的敵軍沒有友軍支援，而且附近的我軍夠多。
fn outnumbered(turn: &Turn, at: Hex) -> bool {
    let ours = turn
        .units
        .iter()
        .filter(|u| u.kind != Kind::Recon && u.pos.distance(at) <= 6)
        .count();
    danger(turn, at) == 0 && ours >= 3
}

/// 下回合可能打到 `h` 的敵軍數量，不計偵察兵。
fn danger(turn: &Turn, h: Hex) -> u32 {
    let near = |e: &&EnemyView| {
        let reach = if e.kind.is_ranged() { 3 } else { 2 };
        e.kind != Kind::Recon && e.pos != h && e.pos.distance(h) <= reach
    };
    turn.enemies.iter().filter(near).count() as u32
}

/// 己方最靠前、還沒有人負責的城市。
fn front_city(info: &Info, turn: &Turn, claimed: &[Hex]) -> Option<Hex> {
    turn.cities
        .iter()
        .filter(|c| c.owner == Some(info.me) && !claimed.contains(&c.pos))
        .map(|c| c.pos)
        .min_by_key(|c| (c.distance(info.enemy_home), *c))
}

/// 占住後最能縮小敵方補給範圍的格子，效果好的在前。
/// 有看得到的敵軍時，讓它斷糧比縮小範圍重要。
fn supply_cuts(field: &Field) -> Vec<Hex> {
    let turn = field.turn;
    let ours = |u: &Unit| u.pos;
    let now = field.enemy_supply_cells(turn.units.iter().map(ours));
    // 只看敵方城市附近的格子；離來源越近，切斷的範圍越大。
    let foe = Some(field.info.me.enemy());
    let sources: Vec<Hex> = turn
        .cities
        .iter()
        .filter(|c| c.owner == foe)
        .map(|c| c.pos)
        .collect();
    let mut cells: Vec<(u32, Hex)> = now
        .iter()
        .copied()
        .filter(|h| !field.enemy_at(*h) && !sources.contains(h))
        .filter_map(|h| {
            let near = sources.iter().map(|s| s.distance(h)).min()?;
            let road = field.terrain(h) == Terrain::Road;
            (near <= 4 && road).then_some((near, h))
        })
        .collect();
    cells.sort();
    cells.truncate(CUTS);
    let score = |area: &[Hex]| {
        let fed = |e: &&EnemyView| area.contains(&e.pos);
        area.len() + 40 * turn.enemies.iter().filter(fed).count()
    };
    let before = score(&now);
    let mut cuts: Vec<(usize, Hex)> = cells
        .into_iter()
        .map(|(_, h)| {
            let blocked = turn.units.iter().map(ours).chain([h]);
            (score(&field.enemy_supply_cells(blocked)), h)
        })
        .filter(|&(after, _)| after + 5 < before)
        .collect();
    cuts.sort();
    cuts.truncate(6);
    cuts.into_iter().map(|(_, h)| h).collect()
}
