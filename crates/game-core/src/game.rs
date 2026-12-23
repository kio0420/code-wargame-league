use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::combat;
use crate::hex::Hex;
use crate::map::Map;
use crate::movement;
use crate::rng::Fnv;
use crate::unit::{Placement, Side, Unit, UnitRef};

pub const MAX_TURNS: u32 = 120;
/// 每方的編組預算。
pub const BUDGET: u32 = 1200;
/// 只能部署在離己方總部這個距離以內。
pub const DEPLOY_RADIUS: u32 = 3;
/// 每座城市每回合的分數。
pub const CITY_POINTS: u32 = 2;
/// 連續幾個回合結束時站在敵方總部上就獲勝。
pub const HQ_HOLD_TURNS: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Hold,
    /// 完整路徑，不含目前所在格。
    Move(Vec<Hex>),
    /// 攻擊一個格子，而不是一個單位。
    Attack(Hex),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub unit: u16,
    pub command: Command,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidReason {
    /// 不存在或已陣亡的單位。
    UnknownUnit,
    /// 同一單位收到多個命令，全部作廢。
    DuplicateOrder,
    EmptyPath,
    OffMap,
    NotAdjacent,
    Impassable,
    TooFar,
    OutOfRange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    InvalidOrder {
        unit: UnitRef,
        reason: InvalidReason,
    },
    Damaged {
        attacker: UnitRef,
        target: UnitRef,
        amount: u32,
    },
    /// 攻擊的格子裡沒有敵軍。
    Missed {
        attacker: UnitRef,
        at: Hex,
    },
    Destroyed {
        unit: UnitRef,
        at: Hex,
    },
    /// 至少走了一格。
    Moved {
        unit: UnitRef,
        from: Hex,
        path: Vec<Hex>,
    },
    Blocked {
        unit: UnitRef,
        wanted: Hex,
    },
    CityCaptured {
        city: Hex,
        by: Side,
    },
    GameEnded(Outcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Headquarters(Side),
    Score(Side),
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupError {
    OverBudget(Side),
    OutsideDeployZone(UnitRef),
    Impassable(UnitRef),
    Overlap(UnitRef),
    TooManyUnits(Side),
}

/// 對戰已經結束，不能再結算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameOver;

#[derive(Clone, Debug)]
pub struct Game {
    map: Map,
    seed: u64,
    turn: u32,
    units: [Vec<Unit>; 2],
    /// 與 `map.cities()` 同順序。
    owners: Vec<Option<Side>>,
    known: [Vec<Option<Side>>; 2],
    scores: [u32; 2],
    /// 各方連續占住敵方總部的回合數。
    hq_hold: [u32; 2],
    outcome: Option<Outcome>,
}

impl Game {
    /// 正式對戰：檢查預算與部署區。`forces` 依紅、藍排列。
    pub fn new(map: Map, forces: [&[Placement]; 2], seed: u64) -> Result<Self, SetupError> {
        for side in Side::ALL {
            let force = forces[side.index()];
            let cost: u64 = force.iter().map(|p| u64::from(p.kind.cost())).sum();
            if cost > u64::from(BUDGET) {
                return Err(SetupError::OverBudget(side));
            }
            for (id, p) in force.iter().enumerate() {
                if p.pos.distance(map.hq(side)) > DEPLOY_RADIUS {
                    let id = id as u16;
                    return Err(SetupError::OutsideDeployZone(UnitRef { side, id }));
                }
            }
        }
        Self::scenario(map, forces, seed)
    }

    /// 自訂局面：不檢查預算與部署區，供測試、教學與表演賽使用。
    pub fn scenario(map: Map, forces: [&[Placement]; 2], seed: u64) -> Result<Self, SetupError> {
        let mut taken = alloc::vec![false; map.size()];
        let mut units = [Vec::new(), Vec::new()];
        for side in Side::ALL {
            for (id, p) in forces[side.index()].iter().enumerate() {
                let id = u16::try_from(id).map_err(|_| SetupError::TooManyUnits(side))?;
                let unit = UnitRef { side, id };
                let cell = map
                    .index(p.pos)
                    .filter(|_| map.enter_cost(p.kind, p.pos).is_some())
                    .ok_or(SetupError::Impassable(unit))?;
                if core::mem::replace(&mut taken[cell], true) {
                    return Err(SetupError::Overlap(unit));
                }
                units[side.index()].push(Unit {
                    id,
                    kind: p.kind,
                    hp: p.kind.max_hp(),
                    pos: p.pos,
                    blocked: false,
                });
            }
        }
        let owners: Vec<Option<Side>> = map
            .cities()
            .iter()
            .map(|&c| Side::ALL.into_iter().find(|&s| map.hq(s) == c))
            .collect();
        Ok(Game {
            known: [owners.clone(), owners.clone()],
            owners,
            map,
            seed,
            turn: 0,
            units,
            scores: [0; 2],
            hq_hold: [0; 2],
            outcome: None,
        })
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn turns_played(&self) -> u32 {
        self.turn
    }

    pub fn scores(&self) -> [u32; 2] {
        self.scores
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// 含陣亡單位；索引等於單位編號。
    pub fn units(&self, side: Side) -> &[Unit] {
        &self.units[side.index()]
    }

    pub fn living(&self, side: Side) -> impl Iterator<Item = &Unit> {
        self.units(side).iter().filter(|u| u.is_alive())
    }

    pub fn city_owner(&self, city: Hex) -> Option<Side> {
        let i = self.map.cities().iter().position(|&c| c == city)?;
        self.owners[i]
    }

    pub(crate) fn known_owners(&self, side: Side) -> &[Option<Side>] {
        &self.known[side.index()]
    }

    /// 結算一回合。順序固定（SPEC 2.5），結果與命令的排列順序無關。
    pub fn step(&mut self, orders: [&[Order]; 2]) -> Result<Vec<Event>, GameOver> {
        if self.outcome.is_some() {
            return Err(GameOver);
        }
        self.turn += 1;
        let mut events = Vec::new();

        // 1. 驗證命令
        let mut paths: BTreeMap<UnitRef, &[Hex]> = BTreeMap::new();
        let mut ranged = Vec::new();
        let mut melee = Vec::new();
        for side in Side::ALL {
            for (id, command) in collect_orders(orders[side.index()]) {
                let unit = UnitRef { side, id };
                match self.validate(unit, command) {
                    Err(reason) => events.push(Event::InvalidOrder { unit, reason }),
                    Ok(Command::Hold) => {}
                    Ok(Command::Move(path)) => {
                        paths.insert(unit, path);
                    }
                    Ok(Command::Attack(at)) if self.unit(unit).kind.is_ranged() => {
                        ranged.push((unit, *at));
                    }
                    Ok(Command::Attack(at)) => melee.push((unit, *at)),
                }
            }
        }

        // 2. 遠程攻擊
        self.resolve_attacks(&ranged, &mut events);
        // 3. 移動
        self.resolve_movement(paths, &mut events);
        // 4. 近戰
        self.resolve_attacks(&melee, &mut events);
        // 5. 工事與橋樑、6. 補給：T03
        // 7. 城市控制與分數
        self.update_cities(&mut events);
        // 8. 視野更新
        self.update_known_owners();

        self.outcome = self.decide();
        if let Some(outcome) = self.outcome {
            events.push(Event::GameEnded(outcome));
        }
        Ok(events)
    }

    /// 完整狀態的雜湊，用來比對不同平台的結算結果。不是密碼學雜湊。
    pub fn state_hash(&self) -> u64 {
        let owner_code = |o: Option<Side>| o.map_or(0, |s| s as u8 + 1);
        let mut h = Fnv::new();
        h.u64(u64::from(crate::ENGINE_VERSION));
        h.u64(self.map.hash());
        h.u64(self.seed);
        h.u64(u64::from(self.turn));
        for side in Side::ALL {
            let i = side.index();
            h.u64(self.units[i].len() as u64);
            for u in &self.units[i] {
                h.byte(u.kind as u8);
                h.u64(u64::from(u.hp));
                h.hex(u.pos);
                h.byte(u8::from(u.blocked));
            }
            h.u64(u64::from(self.scores[i]));
            h.u64(u64::from(self.hq_hold[i]));
            for &o in &self.known[i] {
                h.byte(owner_code(o));
            }
        }
        for &o in &self.owners {
            h.byte(owner_code(o));
        }
        h.byte(match self.outcome {
            None => 0,
            Some(Outcome::Draw) => 1,
            Some(Outcome::Headquarters(s)) => 2 + s as u8,
            Some(Outcome::Score(s)) => 4 + s as u8,
        });
        h.finish()
    }

    fn unit(&self, u: UnitRef) -> &Unit {
        &self.units[u.side.index()][usize::from(u.id)]
    }

    fn unit_mut(&mut self, u: UnitRef) -> &mut Unit {
        &mut self.units[u.side.index()][usize::from(u.id)]
    }

    fn unit_at(&self, side: Side, at: Hex) -> Option<UnitRef> {
        self.living(side)
            .find(|u| u.pos == at)
            .map(|u| UnitRef { side, id: u.id })
    }

    /// `command` 為 `None` 表示同一單位收到多個命令。
    fn validate<'a>(
        &self,
        unit: UnitRef,
        command: Option<&'a Command>,
    ) -> Result<&'a Command, InvalidReason> {
        let me = self.units[unit.side.index()]
            .get(usize::from(unit.id))
            .filter(|u| u.is_alive())
            .ok_or(InvalidReason::UnknownUnit)?;
        let command = command.ok_or(InvalidReason::DuplicateOrder)?;
        match command {
            Command::Hold => {}
            Command::Move(path) => {
                if path.is_empty() {
                    return Err(InvalidReason::EmptyPath);
                }
                let mut from = me.pos;
                let mut left = me.kind.move_points();
                for &to in path {
                    if self.map.terrain(to).is_none() {
                        return Err(InvalidReason::OffMap);
                    }
                    if from.distance(to) != 1 {
                        return Err(InvalidReason::NotAdjacent);
                    }
                    let cost = self
                        .map
                        .enter_cost(me.kind, to)
                        .ok_or(InvalidReason::Impassable)?;
                    // 每格成本都大於 0，因此超長路徑也會很快停在這裡。
                    left = left.checked_sub(cost).ok_or(InvalidReason::TooFar)?;
                    from = to;
                }
            }
            Command::Attack(at) => {
                if self.map.terrain(*at).is_none() {
                    return Err(InvalidReason::OffMap);
                }
                if !(1..=me.kind.range()).contains(&me.pos.distance(*at)) {
                    return Err(InvalidReason::OutOfRange);
                }
            }
        }
        Ok(command)
    }

    /// 同時結算：所有傷害都以這一步開始時的生命計算，再一起扣除。
    fn resolve_attacks(&mut self, attacks: &[(UnitRef, Hex)], events: &mut Vec<Event>) {
        let mut taken: BTreeMap<UnitRef, u32> = BTreeMap::new();
        for &(attacker, at) in attacks {
            let me = self.unit(attacker);
            if !me.is_alive() {
                continue;
            }
            let Some(target) = self.unit_at(attacker.side.enemy(), at) else {
                events.push(Event::Missed { attacker, at });
                continue;
            };
            let terrain = self.map.terrain(at).expect("攻擊目標已驗證在地圖內");
            let roll = combat::roll(self.seed, self.turn, attacker);
            let amount = combat::damage(me.kind, me.hp, self.unit(target).kind, terrain, roll);
            *taken.entry(target).or_default() += amount;
            events.push(Event::Damaged {
                attacker,
                target,
                amount,
            });
        }
        for (target, amount) in taken {
            let unit = self.unit_mut(target);
            unit.hp = unit.hp.saturating_sub(amount);
            if unit.hp == 0 {
                let (at, value) = (unit.pos, unit.kind.cost());
                self.scores[target.side.enemy().index()] += value;
                events.push(Event::Destroyed { unit: target, at });
            }
        }
    }

    fn resolve_movement(&mut self, mut paths: BTreeMap<UnitRef, &[Hex]>, events: &mut Vec<Event>) {
        // 被遠程消滅的單位不移動，也不占格。
        paths.retain(|&u, _| self.unit(u).is_alive());
        let mut positions = BTreeMap::new();
        for side in Side::ALL {
            for u in &mut self.units[side.index()] {
                u.blocked = false;
                if u.is_alive() {
                    positions.insert(UnitRef { side, id: u.id }, u.pos);
                }
            }
        }
        for (u, moved) in movement::resolve(&mut positions, &paths) {
            let unit = self.unit_mut(u);
            let from = unit.pos;
            unit.pos = positions[&u];
            unit.blocked = moved.blocked_by.is_some();
            if !moved.walked.is_empty() {
                events.push(Event::Moved {
                    unit: u,
                    from,
                    path: moved.walked,
                });
            }
            if let Some(wanted) = moved.blocked_by {
                events.push(Event::Blocked { unit: u, wanted });
            }
        }
    }

    fn update_cities(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.owners.len() {
            let city = self.map.cities()[i];
            let occupier = Side::ALL
                .into_iter()
                .find(|&s| self.unit_at(s, city).is_some());
            if let Some(by) = occupier.filter(|_| occupier != self.owners[i]) {
                self.owners[i] = Some(by);
                events.push(Event::CityCaptured { city, by });
            }
            if let Some(owner) = self.owners[i] {
                self.scores[owner.index()] += CITY_POINTS;
            }
        }
        for side in Side::ALL {
            let holding = self.unit_at(side, self.map.hq(side.enemy())).is_some();
            let hold = &mut self.hq_hold[side.index()];
            *hold = if holding { *hold + 1 } else { 0 };
        }
    }

    fn update_known_owners(&mut self) {
        for side in Side::ALL {
            for i in 0..self.owners.len() {
                if self.is_visible(side, self.map.cities()[i]) {
                    self.known[side.index()][i] = self.owners[i];
                }
            }
        }
    }

    fn decide(&self) -> Option<Outcome> {
        match self.hq_hold.map(|t| t >= HQ_HOLD_TURNS) {
            [true, false] => Some(Outcome::Headquarters(Side::Red)),
            [false, true] => Some(Outcome::Headquarters(Side::Blue)),
            // 雙方同時達成時比分數。
            [true, true] => Some(score_outcome(self.scores)),
            [false, false] => (self.turn >= MAX_TURNS).then(|| score_outcome(self.scores)),
        }
    }
}

/// 差距低於較高分的 2% 為平手。
fn score_outcome([red, blue]: [u32; 2]) -> Outcome {
    let gap = u64::from(red.abs_diff(blue));
    if gap == 0 || gap * 100 < u64::from(red.max(blue)) * 2 {
        Outcome::Draw
    } else if red > blue {
        Outcome::Score(Side::Red)
    } else {
        Outcome::Score(Side::Blue)
    }
}

/// 依單位編號整理命令；重複的單位記為 `None`，因此結果與排列順序無關。
fn collect_orders(orders: &[Order]) -> BTreeMap<u16, Option<&Command>> {
    let mut by_unit = BTreeMap::new();
    for order in orders {
        by_unit
            .entry(order.unit)
            .and_modify(|c| *c = None)
            .or_insert(Some(&order.command));
    }
    by_unit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_needs_a_gap_below_two_percent() {
        assert_eq!(score_outcome([0, 0]), Outcome::Draw);
        assert_eq!(score_outcome([1000, 981]), Outcome::Draw);
        assert_eq!(score_outcome([1000, 980]), Outcome::Score(Side::Red));
        assert_eq!(score_outcome([980, 1000]), Outcome::Score(Side::Blue));
    }
}
