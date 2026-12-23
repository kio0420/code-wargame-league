//! 策略共用的一回合工具：已知資訊、下令，以及避免友軍互相擋路。
use bot_abi::Turn;
use game_core::{
    Command, Cover, EnemyView, Hex, Kind, Order, Placement, Strike, Terrain, Unit, Works, damage,
    supply_area,
};

use crate::{Info, grid::*};

pub struct Field<'a> {
    pub info: &'a Info,
    pub turn: &'a Turn,
    works: Grid<Works>,
    /// 各兵種進入每一格的成本。
    enter: [Grid<u8>; 5],
    pub enemies: Grid<bool>,
    /// 已決定停在這裡的友軍。
    settled: Grid<bool>,
    /// 還沒下令的友軍，可能留在原地。
    undecided: Grid<bool>,
    orders: Vec<Order>,
}

impl<'a> Field<'a> {
    pub fn new(info: &'a Info, turn: &'a Turn) -> Self {
        let mark = |cells: &mut dyn Iterator<Item = Hex>| {
            let mut grid = Grid::new(&info.map, false);
            cells.for_each(|h| grid.set(h, true));
            grid
        };
        let mut works = Grid::new(&info.map, Works::default());
        for w in &turn.works {
            works.set(w.pos, w.works);
        }
        let bridge = |h| works.get(h).is_some_and(|w: Works| w.bridge);
        Field {
            enter: std::array::from_fn(|k| entry_costs(&info.map, Kind::ALL[k], bridge)),
            enemies: mark(&mut turn.enemies.iter().map(|e| e.pos)),
            undecided: mark(&mut turn.units.iter().map(|u| u.pos)),
            settled: mark(&mut std::iter::empty()),
            works,
            info,
            turn,
            orders: Vec::new(),
        }
    }

    pub fn bridge(&self, h: Hex) -> bool {
        self.works.get(h).is_some_and(|w| w.bridge)
    }

    pub fn fort(&self, h: Hex) -> u8 {
        self.works.get(h).map_or(0, |w| w.fort)
    }

    pub fn enemy_at(&self, h: Hex) -> bool {
        self.enemies.get(h) == Some(true)
    }

    pub fn terrain(&self, h: Hex) -> Terrain {
        self.info.map.terrain(h).unwrap_or(Terrain::Plain)
    }

    pub fn cover(&self, kind: Kind, at: Hex) -> Cover {
        Cover {
            kind,
            terrain: self.terrain(at),
            fort: self.fort(at),
        }
    }

    /// 以平均亂數估計 `u` 攻擊 `enemy` 的傷害。
    pub fn hit(&self, u: &Unit, enemy: &EnemyView) -> u32 {
        let strike = Strike {
            kind: u.kind,
            hp: u.hp,
            weakened: u.cut_turns >= game_core::WEAKENED_AFTER,
        };
        damage(strike, self.cover(enemy.kind, enemy.pos), 1000)
    }

    /// 到全圖各處的路，避開敵軍與已決定停留的友軍。
    pub fn paths(&self, u: &Unit) -> Paths {
        self.search(u, u32::MAX / 2)
    }

    /// 同 `paths`，但只找這回合走得到的格子，運算量少很多。
    pub fn reach(&self, u: &Unit) -> Paths {
        self.search(u, u.kind.move_points())
    }

    fn search(&self, u: &Unit, limit: u32) -> Paths {
        let closed = [&self.enemies, &self.settled];
        Paths::search(self.enter(u.kind), u.pos, limit, &closed)
    }

    pub fn enter(&self, kind: Kind) -> &Grid<u8> {
        &self.enter[kind as usize]
    }

    /// 這回合能不能停在 `h`，不會和友軍相撞。
    pub fn free(&self, h: Hex) -> bool {
        self.settled.get(h) == Some(false) && self.undecided.get(h) == Some(false)
    }

    /// 開始替 `u` 決定，它原本的格子因此可能空出來。
    pub fn begin(&mut self, u: &Unit) {
        self.undecided.set(u.pos, false);
    }

    pub fn give(&mut self, u: &Unit, command: Command) {
        let stop = match &command {
            Command::Move(path) => path.last().copied().unwrap_or(u.pos),
            _ => u.pos,
        };
        self.settled.set(stop, true);
        self.undecided.set(u.pos, false);
        self.orders.push(Order {
            unit: u.id,
            command,
        });
    }

    pub fn finish(self) -> Vec<Order> {
        self.orders
    }

    /// 射程內最值得打的敵軍：能消滅的優先，其次是造成的損失最多。
    pub fn best_target(&self, u: &Unit) -> Option<Hex> {
        self.turn
            .enemies
            .iter()
            .filter(|e| e.pos.distance(u.pos) <= u.kind.range())
            .max_by_key(|e| {
                let hit = self.hit(u, e).min(e.hp);
                let value = hit * e.kind.cost() / e.kind.max_hp();
                let kill = hit == e.hp;
                (e.pos == self.info.home, kill, value, e.pos)
            })
            .map(|e| e.pos)
    }

    /// 射程內有敵軍就攻擊。
    pub fn attack(&mut self, u: &Unit) -> bool {
        let target = self.best_target(u);
        if let Some(at) = target {
            self.give(u, Command::Attack(at));
        }
        target.is_some()
    }

    /// 往 `goal` 前進，只走這回合走得到、而且不會撞上友軍的部分。
    /// 已經到達或動不了時，改為築工事。
    pub fn advance(&mut self, u: &Unit, paths: &Paths, goal: Hex) {
        let mut path = paths
            .approach(goal)
            .map_or(Vec::new(), |(_, end)| paths.to(end));
        while path
            .last()
            .is_some_and(|&h| paths.cost(h) > Some(u.kind.move_points()) || !self.free(h))
        {
            path.pop();
        }
        if path.is_empty() {
            self.dig_in(u);
        } else {
            self.give(u, Command::Move(path));
        }
    }

    pub fn dig_in(&mut self, u: &Unit) {
        let can = self.fort(u.pos) < u.kind.max_fort() && self.terrain(u.pos) != Terrain::River;
        self.give(u, if can { Command::Fortify } else { Command::Hold });
    }

    /// 依已知資訊估計敵方的補給範圍；`blockers` 是假設我方占住的格子。
    pub fn enemy_supply(&self, blockers: impl Iterator<Item = Hex>) -> Grid<bool> {
        let mut grid = Grid::new(&self.info.map, false);
        for h in self.enemy_supply_cells(blockers) {
            grid.set(h, true);
        }
        grid
    }

    pub fn enemy_supply_cells(&self, blockers: impl Iterator<Item = Hex>) -> Vec<Hex> {
        let foe = Some(self.info.me.enemy());
        let sources = self.turn.cities.iter().filter(|c| c.owner == foe);
        let bridge = |h| self.bridge(h);
        supply_area(&self.info.map, sources.map(|c| c.pos), blockers, bridge)
    }
}

/// 可部署的格子，依離總部的遠近排列；同距離時靠近敵方的優先。
pub fn deploy_zone(info: &Info) -> Vec<Hex> {
    let mut zone: Vec<Hex> = Grid::new(&info.map, ())
        .iter()
        .map(|(h, ())| h)
        .filter(|&h| h.distance(info.home) <= info.deploy_radius)
        .filter(|&h| info.map.terrain(h) != Some(Terrain::River))
        .collect();
    zone.sort_by_key(|&h| (h.distance(info.home), h.distance(info.enemy_home), h));
    zone
}

/// 第一個單位放在總部，其餘依序往外排。
pub fn deploy(info: &Info, force: &[Kind]) -> Vec<Placement> {
    let cells = deploy_zone(info);
    force
        .iter()
        .zip(cells)
        .map(|(&kind, pos)| Placement { kind, pos })
        .collect()
}

/// 最靠近 `to` 的單位先下令，後面的人才知道前面走了沒有。
pub fn front_first(turn: &Turn, to: Hex) -> Vec<&Unit> {
    let mut units: Vec<&Unit> = turn.units.iter().collect();
    units.sort_by_key(|u| (u.pos.distance(to), u.id));
    units
}
