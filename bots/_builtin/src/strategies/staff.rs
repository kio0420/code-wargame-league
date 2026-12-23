use bot_abi::Turn;
use game_core::{Command, EnemyView, Hex, Kind, Order, Placement, Strike, Unit, damage};

use crate::{Info, Strategy, field::*, grid::*};

/// 參謀：以影響力地圖估計各處的敵我實力，再對每個單位的所有走法評分，
/// 並重複幾輪，讓單位配合彼此的決定。
pub struct Staff {
    /// 最近看到、現在看不到的敵軍，以及最後看到的回合。
    memory: Vec<(u16, EnemyView)>,
}

const FORCE: [Kind; 9] = [
    Kind::Infantry,
    Kind::Armor,
    Kind::Armor,
    Kind::Armor,
    Kind::Infantry,
    Kind::Artillery,
    Kind::Recon,
    Kind::Infantry,
    Kind::Infantry,
];

/// 看不到的敵軍記住幾回合。
const REMEMBER: u16 = 4;
/// 重新考慮每個單位的次數。
const ROUNDS: usize = 3;
/// 敵軍離總部這麼近時回防。
const ALARM: u32 = 5;

/// 一個單位這回合的打算。
#[derive(Clone, Copy, PartialEq)]
struct Choice {
    stop: Hex,
    target: Option<Hex>,
}

struct Plan<'a> {
    field: &'a Field<'a>,
    enemies: &'a [EnemyView],
    /// 每格下回合可能受到的攻擊力（攻擊 × 生命比例 × 100）。
    threat: Grid<u32>,
    /// 敵軍的影響力，隨距離遞減。
    pressure: Grid<u32>,
}

impl Strategy for Staff {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        (Staff { memory: vec![] }, deploy(info, &FORCE))
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut field = Field::new(info, turn);
        self.remember(turn);
        let enemies: Vec<EnemyView> = self.memory.iter().map(|(_, e)| *e).collect();
        let (goals, choices) = decide(&field, &enemies);

        // 前面的人先走，後面的才能跟上。
        let mut order: Vec<usize> = (0..turn.units.len()).collect();
        order.sort_by_key(|&i| (turn.units[i].pos.distance(info.enemy_home), i));
        for i in order {
            let u = &turn.units[i];
            field.begin(u);
            let choice = choices[i];
            if let Some(at) = choice.target {
                field.give(u, Command::Attack(at));
            } else if choice.stop == u.pos {
                field.dig_in(u);
            } else {
                let path = field.reach(u).to(choice.stop);
                if !path.is_empty() && field.free(choice.stop) {
                    field.give(u, Command::Move(path));
                } else {
                    let paths = field.paths(u);
                    field.advance(u, &paths, goals[i]);
                }
            }
        }
        field.finish()
    }
}

impl Staff {
    fn remember(&mut self, turn: &Turn) {
        let seen = |id| turn.enemies.iter().any(|e| e.id == id);
        // 現在看得到那一格卻沒有敵軍，代表它已經離開。
        let watched = |h: Hex| {
            turn.units
                .iter()
                .any(|u| u.pos.distance(h) <= u.kind.sight())
        };
        self.memory
            .retain(|(t, e)| !seen(e.id) && !watched(e.pos) && turn.turn - t <= REMEMBER);
        self.memory
            .extend(turn.enemies.iter().map(|e| (turn.turn, *e)));
        self.memory.sort_by_key(|(_, e)| e.id);
    }
}

fn decide(field: &Field, enemies: &[EnemyView]) -> (Vec<Hex>, Vec<Choice>) {
    let (info, turn) = (field.info, field.turn);
    let mut plan = Plan {
        field,
        enemies,
        threat: Grid::new(&info.map, 0),
        pressure: Grid::new(&info.map, 0),
    };
    plan.measure();

    let goals = plan.goals();
    let reach: Vec<Paths> = turn
        .units
        .iter()
        .map(|u| {
            let limit = u.kind.move_points();
            Paths::search(field.enter(u.kind), u.pos, limit, &[&field.enemies])
        })
        .collect();
    // 由目標往回算，得到每一格離目標多遠。
    let mut distance: Vec<((Kind, Hex), Paths)> = vec![];
    let shared: Vec<usize> = turn
        .units
        .iter()
        .zip(&goals)
        .map(|(u, &goal)| {
            let key = (u.kind, goal);
            distance
                .iter()
                .position(|(k, _)| *k == key)
                .unwrap_or_else(|| {
                    let paths = Paths::search(field.enter(u.kind), goal, 400, &[]);
                    distance.push((key, paths));
                    distance.len() - 1
                })
        })
        .collect();

    let mut choices: Vec<Choice> = turn
        .units
        .iter()
        .map(|u| Choice {
            stop: u.pos,
            target: None,
        })
        .collect();
    for _ in 0..ROUNDS {
        let before = choices.clone();
        for (i, u) in turn.units.iter().enumerate() {
            let stay = |target| Choice {
                stop: u.pos,
                target,
            };
            let attacks = turn
                .enemies
                .iter()
                .filter(|e| e.pos.distance(u.pos) <= u.kind.range())
                .map(|e| stay(Some(e.pos)));
            let moves = reach[i]
                .reached()
                .map(|(stop, _)| Choice { stop, target: None });
            let best = attacks
                .chain(moves)
                .filter(|c| {
                    let clash = |(j, other): (usize, &Choice)| j != i && other.stop == c.stop;
                    !choices.iter().enumerate().any(clash)
                })
                .max_by_key(|c| {
                    (
                        plan.score(i, u, *c, &choices, &distance[shared[i]].1),
                        c.stop,
                        c.target,
                    )
                });
            choices[i] = best.unwrap_or(stay(None));
        }
        if choices == before {
            break;
        }
    }
    (goals, choices)
}

impl Plan<'_> {
    fn measure(&mut self) {
        let field = self.field;
        let map = &field.info.map;
        for e in self.enemies {
            let power = e.kind.attack() * e.hp * 100 / e.kind.max_hp();
            // 近戰單位這回合移動，下回合才能打；砲兵與已相鄰者可以立刻打。
            let limit = if e.kind.is_ranged() {
                0
            } else {
                e.kind.move_points()
            };
            let paths = Paths::search(field.enter(e.kind), e.pos, limit, &[]);
            let mut hit = Grid::new(map, false);
            if e.kind.is_ranged() {
                for (h, _) in Grid::new(map, ()).iter() {
                    hit.set(h, h.distance(e.pos) <= e.kind.range());
                }
            } else {
                for (h, _) in paths.reached() {
                    neighbors(h).for_each(|n| hit.set(n, true));
                }
            }
            for (h, reached) in hit.iter() {
                if reached {
                    self.threat.set(h, self.threat.get(h).unwrap_or(0) + power);
                }
                let far = h.distance(e.pos);
                if far < 6 {
                    let old = self.pressure.get(h).unwrap_or(0);
                    self.pressure.set(h, old + power * (6 - far) / 6);
                }
            }
        }
    }

    /// 替每個單位選一個長期目標：回防、奪城，或進攻總部。
    fn goals(&self) -> Vec<Hex> {
        let (info, turn) = (self.field.info, self.field.turn);
        let intruder = self
            .enemies
            .iter()
            .filter(|e| e.pos.distance(info.home) <= ALARM)
            .min_by_key(|e| (e.pos.distance(info.home), e.pos));
        let mut goals = vec![info.enemy_home; turn.units.len()];
        let mut idle: Vec<usize> = (0..turn.units.len()).collect();
        let mut assign = |idle: &mut Vec<usize>, goal: Hex, fits: &dyn Fn(&Unit) -> bool| {
            let best = idle
                .iter()
                .copied()
                .filter(|&i| fits(&turn.units[i]))
                .min_by_key(|&i| {
                    let u = &turn.units[i];
                    (u.pos.distance(goal) * 12 / u.kind.movement(), i)
                });
            if let Some(i) = best {
                goals[i] = goal;
                idle.retain(|&j| j != i);
            }
        };
        assign(&mut idle, info.home, &|u| u.kind == Kind::Infantry);
        if let Some(e) = intruder {
            for _ in 0..3 {
                assign(&mut idle, e.pos, &|u| u.pos.distance(info.home) <= 9);
            }
        }
        let mut cities: Vec<Hex> = turn
            .cities
            .iter()
            .filter(|c| c.owner != Some(info.me) && c.pos != info.enemy_home)
            .map(|c| c.pos)
            .collect();
        cities.sort_by_key(|&c| (c.distance(info.home), c));
        for city in cities {
            assign(&mut idle, city, &|u| u.kind != Kind::Artillery);
        }
        goals
    }

    fn score(
        &self,
        i: usize,
        u: &Unit,
        choice: Choice,
        choices: &[Choice],
        distance: &Paths,
    ) -> i64 {
        let field = self.field;
        let info = field.info;
        let at = choice.stop;
        let worth = |kind: Kind| i64::from(kind.cost());
        let mut score = 0;

        // 進度：離目標越近越好。
        let steps = i64::from(distance.cost(at).unwrap_or(400));
        score -= steps * 3;

        // 攻擊：傷害換算成對方的花費；能集火消滅時加分。
        if let Some(target) = choice.target
            && let Some(e) = field.turn.enemies.iter().find(|e| e.pos == target)
        {
            let others: u32 = field
                .turn
                .units
                .iter()
                .zip(choices)
                .enumerate()
                .filter(|&(j, (_, c))| j != i && c.target == Some(target))
                .map(|(_, (friend, _))| field.hit(friend, e))
                .sum();
            let left = e.hp.saturating_sub(others);
            let hit = field.hit(u, e).min(left);
            score += i64::from(hit) * worth(e.kind) * 2 / i64::from(e.kind.max_hp());
            if left > 0 && hit == left {
                score += worth(e.kind);
            }
            if target.distance(info.home) <= 1 {
                score += 60;
            }
        } else if field.fort(at) < u.kind.max_fort() && at == u.pos {
            score += 2;
        }

        // 風險：下回合可能受到的傷害。附近友軍多時，敵軍要分散火力。
        let friends: u32 = field
            .turn
            .units
            .iter()
            .zip(choices)
            .enumerate()
            .filter(|&(j, (_, c))| j != i && c.stop.distance(at) <= 3)
            .map(|(_, (f, c))| {
                f.kind.attack() * f.hp * 100 / f.kind.max_hp() * (6 - c.stop.distance(at)) / 6
            })
            .sum();
        let threat = self.threat.get(at).unwrap_or(0);
        if threat > 0 {
            let strike = Strike {
                kind: Kind::Infantry,
                hp: Kind::Infantry.max_hp(),
                weakened: false,
            };
            // 以一個滿血步兵的傷害換算總攻擊力。
            let one = damage(strike, field.cover(u.kind, at), 1000);
            let full =
                u64::from(one) * u64::from(threat) / u64::from(Kind::Infantry.attack() * 100);
            let loss = i64::try_from(full).unwrap_or(0).min(i64::from(u.hp)) * worth(u.kind)
                / i64::from(u.kind.max_hp());
            let pressure = i64::from(self.pressure.get(at).unwrap_or(0));
            let ours = i64::from(friends + u.kind.attack() * u.hp * 100 / u.kind.max_hp());
            score -= loss * pressure / (pressure + ours).max(1);
        }

        // 能打到敵軍的位置比較好，砲兵盡量保持距離。
        let near = self.enemies.iter().map(|e| e.pos.distance(at)).min();
        if let Some(near) = near.filter(|_| choice.target.is_none()) {
            if near <= u.kind.range() && u.kind != Kind::Recon {
                score += 15;
            }
            if u.kind.is_ranged() && near <= 1 {
                score -= 40;
            }
        }

        if at == info.enemy_home {
            score += 400;
        }
        let city = field.turn.cities.iter().find(|c| c.pos == at);
        if city.is_some_and(|c| c.owner != Some(info.me)) {
            score += 40;
        }
        score
    }
}
