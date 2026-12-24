//! 自動戰報：優勢曲線、關鍵時刻與給作者的診斷。
//!
//! 只用整數與固定模板，相同的對戰必定得到相同的文字。計算方式公開在 `docs/REPORT.md`。
use std::collections::BTreeMap;

use game_core::{
    Event, Game, Hex, InvalidReason, Kind, MAX_TURNS, Map, Outcome, Side, Terrain, UnitRef,
    supply_area,
};

use crate::{Playback, Reason};

/// 每座控制的城市（含總部）值多少優勢。
pub const CITY_VALUE: i32 = 100;
/// 斷補給的單位少算幾分之一。
const CUT_PENALTY: i32 = 2;
/// 關鍵時刻最多橫跨幾回合。
const WINDOW: usize = 3;
/// 優勢變化至少要這麼大，大約是一個步兵，才算關鍵時刻。
const MIN_SWING: i32 = 100;
const MAX_MOMENTS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// 勝負與整場走勢。
    pub headline: String,
    /// 依時間排列。
    pub moments: Vec<Moment>,
    /// 每回合結束後的優勢，正數是紅方領先。索引 0 是開局。
    pub advantage: Vec<i32>,
}

/// 第 `from` 回合結束後，到第 `to` 回合結束為止。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    pub from: usize,
    pub to: usize,
    /// 優勢變化，正數是對紅方有利。
    pub change: i32,
    pub text: String,
}

impl Report {
    pub fn new(p: &Playback) -> Self {
        let advantage: Vec<i32> = p.games.iter().map(advantage).collect();
        let swings = swings(&advantage);
        // 一樣大時取最早的。
        let biggest = swings.iter().rev().max_by_key(|s| s.2.abs()).copied();
        let moments = swings
            .iter()
            .map(|&swing| {
                let (from, to, change) = swing;
                let text = narrate(p, &advantage, from, to, Some(swing) == biggest);
                Moment {
                    from,
                    to,
                    change,
                    text,
                }
            })
            .collect();
        Report {
            headline: headline(p, &advantage),
            moments,
            advantage,
        }
    }
}

/// 紅方優勢減藍方優勢：兵力 + 城市 − 斷補給的損失。
pub fn advantage(game: &Game) -> i32 {
    let [red, blue] = Side::ALL.map(|s| {
        let owned = |c: &&Hex| game.city_owner(**c) == Some(s);
        let cities = game.map().cities().iter().filter(owned).count() as i32;
        strength(game, s) + cities * CITY_VALUE
    });
    red - blue
}

/// 戰力：每個單位的花費依剩餘生命折算，斷補給時減半。
fn strength(game: &Game, side: Side) -> i32 {
    game.living(side)
        .map(|u| {
            let value = (u.kind.cost() * u.hp / u.kind.max_hp()) as i32;
            if u.cut_turns > 0 {
                value - value / CUT_PENALTY
            } else {
                value
            }
        })
        .sum()
}

/// 互不重疊、變化最大的幾段，依時間排列。
fn swings(advantage: &[i32]) -> Vec<(usize, usize, i32)> {
    let last = advantage.len() - 1;
    let mut all: Vec<_> = (0..last)
        .map(|from| {
            let (mut from, mut to) = (from, (from + WINDOW).min(last));
            let sign = (advantage[to] - advantage[from]).signum();
            // 去掉頭尾沒有幫助的回合。
            while from + 1 < to && (advantage[from + 1] - advantage[from]) * sign <= 0 {
                from += 1;
            }
            while from + 1 < to && (advantage[to] - advantage[to - 1]) * sign <= 0 {
                to -= 1;
            }
            (from, to, advantage[to] - advantage[from])
        })
        .filter(|s| s.2.abs() >= MIN_SWING)
        .collect();
    all.sort_by_key(|&(from, to, change)| (-change.abs(), from, to));
    let mut chosen: Vec<(usize, usize, i32)> = vec![];
    for s in all {
        if chosen.len() < MAX_MOMENTS && chosen.iter().all(|c| s.1 <= c.0 || c.1 <= s.0) {
            chosen.push(s);
        }
    }
    chosen.sort();
    chosen
}

fn headline(p: &Playback, advantage: &[i32]) -> String {
    let game = p.last();
    let turn = game.turns_played();
    let [red, blue] = game.scores();
    let mut text = match (&p.forfeits, game.outcome()) {
        ([None, None], Some(Outcome::Headquarters(s))) => {
            let (winner, loser) = (side_name(s), side_name(s.enemy()));
            format!("第 {turn} 回合，{winner}守住{loser}總部，提前獲勝。")
        }
        ([None, None], Some(Outcome::Score(s))) => {
            let (high, low) = (red.max(blue), red.min(blue));
            let winner = side_name(s);
            format!("打滿 {MAX_TURNS} 回合，{winner}以 {high} 比 {low} 獲勝。")
        }
        ([None, None], _) => {
            format!("打滿 {MAX_TURNS} 回合，紅軍 {red} 分、藍軍 {blue} 分，差距太小，平手。")
        }
        (forfeits, _) => {
            // 沒有完成的那一回合不在紀錄裡。
            let when = match (turn, forfeits) {
                (0, [Some(Reason::BadDeployment), _] | [_, Some(Reason::BadDeployment)]) => {
                    "部署時".to_string()
                }
                _ => format!("第 {} 回合", turn + 1),
            };
            let failed: Vec<String> = Side::ALL
                .iter()
                .filter_map(|s| Some((s, forfeits[s.index()]?)))
                .map(|(s, r)| format!("{}的程式{}", side_name(*s), reason_name(r)))
                .collect();
            let end = if failed.len() == 2 {
                "平手"
            } else {
                "判負"
            };
            format!("{when}，{}，{end}。", failed.join("，"))
        }
    };
    let mut leads: Vec<i32> = advantage
        .iter()
        .map(|&a| leader(a))
        .filter(|&l| l != 0)
        .collect();
    leads.dedup();
    if leads.len() > 1 {
        text += &format!("優勢易手 {} 次。", leads.len() - 1);
    }
    text
}

/// 紅方領先是 1，藍方是 -1，接近是 0。免得在零附近來回時重複計算易手。
fn leader(advantage: i32) -> i32 {
    if advantage.abs() < MIN_SWING / 2 {
        0
    } else {
        advantage.signum()
    }
}

fn narrate(p: &Playback, advantage: &[i32], from: usize, to: usize, biggest: bool) -> String {
    let change = advantage[to] - advantage[from];
    let winner = if change > 0 { Side::Red } else { Side::Blue };
    let loser = winner.enemy();
    let mut parts = vec![];

    // 斷補給：只寫人數最多的那一回合。
    let cut = |n: usize| {
        let of_loser = |e: &&Event| matches!(e, Event::SupplyLost { unit } if unit.side == loser);
        p.events[n].iter().filter(of_loser).count()
    };
    if let Some(n) = (from..to)
        .rev()
        .max_by_key(|&n| cut(n))
        .filter(|&n| cut(n) > 0)
    {
        let cause = cut_cause(&p.games[n], &p.games[n + 1], &p.events[n], loser);
        let cause = cause.map_or(String::new(), |c| c + "，");
        parts.push(format!(
            "{cause}{} {} 個單位失去補給",
            side_name(loser),
            cut(n)
        ));
    }

    let events = || p.events[from..to].iter().flatten();
    let destroyed = |side: Side| {
        let mut kinds = [0; 5];
        for e in events() {
            if let Event::Destroyed { unit, .. } = e
                && unit.side == side
            {
                kinds[kind_of(p, *unit) as usize] += 1;
            }
        }
        counts(Kind::ALL.map(kind_name).into_iter().zip(kinds), " 個", "、")
    };
    let lost = destroyed(loser);
    if !lost.is_empty() {
        parts.push(format!("{}損失{lost}", side_name(loser)));
    }
    let mut cities: Vec<Hex> = vec![];
    for e in events() {
        if let Event::CityCaptured { city, by } = e {
            cities.retain(|c| c != city);
            if *by == winner {
                cities.push(*city);
            }
        }
    }
    if !cities.is_empty() {
        let map = p.games[0].map();
        let is_hq = |c: &Hex| Side::ALL.iter().any(|&s| map.hq(s) == *c);
        let (hqs, others): (Vec<Hex>, Vec<Hex>) = cities.into_iter().partition(is_hq);
        let mut names: Vec<String> = hqs.iter().map(|&c| city_name(map, c)).collect();
        match others[..] {
            [] => {}
            [one] => names.push(city_name(map, one)),
            _ => names.push(format!(" {} 座城市", others.len())),
        }
        let names = names.join("和");
        parts.push(format!("{}占領{names}", side_name(winner)));
    }
    if parts.is_empty() {
        let restored =
            |e: &&Event| matches!(e, Event::SupplyRestored { unit } if unit.side == winner);
        parts.push(match events().filter(restored).count() {
            0 => format!("雙方交火，{}受創較重", side_name(loser)),
            n => format!("{} {n} 個單位恢復補給", side_name(winner)),
        });
    }
    let own = destroyed(winner);
    if !own.is_empty() {
        parts.push(format!("{}也損失{own}", side_name(winner)));
    }

    let when = if to - from == 1 {
        format!("第 {to} 回合")
    } else {
        format!("第 {} 到 {to} 回合", from + 1)
    };
    let mut text = format!("{when}，{}。", parts.join("；"));
    let [before, after] = [from, to].map(|n| strength(&p.games[n], loser));
    if after < before {
        let percent = (before - after) * 100 / before;
        if percent >= 5 {
            text += &format!("{}戰力下降 {percent}%。", side_name(loser));
        }
    }
    if leader(advantage[from]) * leader(advantage[to]) < 0 {
        text += &format!("優勢轉到{}手上。", side_name(winner));
    }
    if biggest {
        text += "這是本場最大的優勢變化。";
    }
    text
}

/// 找出誰切斷了 `side` 的補給：假設某個敵軍不在場，看能救回幾個單位，取最多的那一個。
fn cut_cause(before: &Game, after: &Game, events: &[Event], side: Side) -> Option<String> {
    let map = after.map();
    let lost: Vec<Hex> = events
        .iter()
        .filter_map(|e| match e {
            Event::SupplyLost { unit } if unit.side == side => {
                Some(after.units(side)[usize::from(unit.id)].pos)
            }
            _ => None,
        })
        .collect();
    let enemies: Vec<_> = after.living(side.enemy()).collect();
    // 補給在城市易手之前結算，所以用回合開始時的歸屬。
    let owned = |c: &Hex| before.city_owner(*c) == Some(side);
    let saved = |id: u16| {
        let blockers = enemies.iter().filter(|e| e.id != id).map(|e| e.pos);
        let sources = map.cities().iter().copied().filter(owned);
        let area = supply_area(map, sources, blockers, |h| after.works(h).bridge);
        lost.iter().filter(|h| area.contains(h)).count()
    };
    let (_, cause) = enemies
        .iter()
        .map(|e| (saved(e.id), e))
        .rev()
        .max_by_key(|(n, _)| *n)
        .filter(|(n, _)| *n > 0)?;
    let who = format!("{}{}", side_name(side.enemy()), kind_name(cause.kind));
    let what = if map.cities().contains(&cause.pos) {
        format!("占住{}", city_name(map, cause.pos))
    } else if map.terrain(cause.pos) == Some(Terrain::Road) {
        format!("切斷{}道路", region(map, cause.pos))
    } else {
        format!("切斷{}補給線", region(map, cause.pos))
    };
    Some(who + &what)
}

/// 一方在一場或多場裡的失誤與損失。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diagnosis {
    /// 每種不合法命令發生在哪些回合，同一回合可能出現多次。
    pub invalid: BTreeMap<&'static str, Vec<u32>>,
    /// 被各兵種擊敗的單位數，依 `Kind::ALL` 排列。
    pub by_kind: [u32; 5],
    /// 因斷補給而陣亡的單位數。
    pub starved: u32,
    /// 陣亡地點的地形，依 `TERRAINS` 排列。
    pub by_terrain: [u32; 6],
}

const TERRAINS: [(Terrain, &str); 6] = [
    (Terrain::Plain, "平原"),
    (Terrain::Road, "道路"),
    (Terrain::Forest, "森林"),
    (Terrain::Mountain, "山地"),
    (Terrain::City, "城市"),
    (Terrain::River, "橋上"),
];

impl Diagnosis {
    /// 重播檔已精簡命令，所以由重播診斷時，不含對不存在或已陣亡單位下的命令。
    pub fn new(p: &Playback, side: Side) -> Self {
        let mut d = Diagnosis::default();
        for (turn, events) in (1..).zip(&p.events) {
            for e in events {
                match e {
                    Event::InvalidOrder { unit, reason } if unit.side == side => {
                        d.invalid
                            .entry(invalid_name(*reason))
                            .or_default()
                            .push(turn);
                    }
                    Event::Destroyed { unit, at } if unit.side == side => {
                        d.destroyed(p, events, *unit, *at);
                    }
                    _ => {}
                }
            }
        }
        d
    }

    fn destroyed(&mut self, p: &Playback, events: &[Event], unit: UnitRef, at: Hex) {
        let mut damage = [0; 5];
        let mut hunger = 0;
        for e in events {
            match e {
                Event::Damaged {
                    attacker,
                    target,
                    amount,
                } if *target == unit => damage[kind_of(p, *attacker) as usize] += amount,
                Event::Starved { unit: u, amount } if *u == unit => hunger += amount,
                _ => {}
            }
        }
        // 算在最後一回合傷害最多的兵種頭上。
        let most = (0..5).rev().max_by_key(|&k| damage[k]).unwrap_or(0);
        if hunger > damage[most] {
            self.starved += 1;
        } else {
            self.by_kind[most] += 1;
        }
        let terrain = p.games[0].map().terrain(at);
        if let Some(i) = TERRAINS.iter().position(|t| Some(t.0) == terrain) {
            self.by_terrain[i] += 1;
        }
    }

    pub fn add(&mut self, other: &Diagnosis) {
        for (reason, turns) in &other.invalid {
            self.invalid.entry(reason).or_default().extend(turns);
        }
        let sum = |a: &mut [u32], b: &[u32]| a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
        sum(&mut self.by_kind, &other.by_kind);
        sum(&mut self.by_terrain, &other.by_terrain);
        self.starved += other.starved;
    }

    /// `turns` 決定要不要列出回合。合計多場時沒有意義。
    pub fn lines(&self, turns: bool) -> Vec<String> {
        let mut lines = vec![];
        for (reason, at) in &self.invalid {
            let mut line = format!("不合法命令：{reason} {} 次", at.len());
            if turns {
                let mut shown = at.clone();
                shown.dedup();
                let more = if shown.len() > 8 { "等" } else { "" };
                let shown: Vec<String> = shown.iter().take(8).map(u32::to_string).collect();
                line += &format!("，第 {} 回合{more}", shown.join("、"));
            }
            lines.push(line);
        }
        if self.invalid.is_empty() {
            lines.push("沒有不合法命令".into());
        }
        let total = self.by_kind.iter().sum::<u32>() + self.starved;
        if total == 0 {
            lines.push("沒有損失單位".into());
            return lines;
        }
        lines.push(format!("損失 {total} 個單位"));
        let kinds = Kind::ALL.map(kind_name).into_iter().zip(self.by_kind);
        let mut killers: Vec<_> = kinds.chain([("斷補給", self.starved)]).collect();
        killers.sort_by_key(|k| std::cmp::Reverse(k.1));
        lines.push(format!("敗給：{}", counts(killers.into_iter(), "", "、")));
        let mut places: Vec<_> = TERRAINS.iter().map(|t| t.1).zip(self.by_terrain).collect();
        places.sort_by_key(|k| std::cmp::Reverse(k.1));
        lines.push(format!(
            "陣亡地點：{}",
            counts(places.into_iter(), "", "、")
        ));
        lines
    }
}

/// 例如「步兵 2 個、砲兵 1 個」，略過 0。全部是 0 時回傳空字串。
fn counts(items: impl Iterator<Item = (&'static str, u32)>, unit: &str, between: &str) -> String {
    let shown: Vec<String> = items
        .filter(|&(_, n)| n > 0)
        .map(|(name, n)| format!("{name} {n}{unit}"))
        .collect();
    shown.join(between)
}

fn kind_of(p: &Playback, unit: UnitRef) -> Kind {
    p.games[0].units(unit.side)[usize::from(unit.id)].kind
}

/// 把地圖分成九宮格的方位。
fn region(map: &Map, at: Hex) -> &'static str {
    let row = i32::from(at.r);
    let col = i32::from(at.q) + row.div_euclid(2);
    let third = |n: i32, size: u8| (n * 3 / i32::from(size)).clamp(0, 2) as usize;
    [
        ["西北側", "北側", "東北側"],
        ["西側", "中央", "東側"],
        ["西南側", "南側", "東南側"],
    ][third(row, map.height())][third(col, map.width())]
}

fn city_name(map: &Map, at: Hex) -> String {
    match Side::ALL.into_iter().find(|&s| map.hq(s) == at) {
        Some(s) => format!("{}總部", side_name(s)),
        None => format!("{}城市", region(map, at)),
    }
}

fn side_name(side: Side) -> &'static str {
    ["紅軍", "藍軍"][side.index()]
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Infantry => "步兵",
        Kind::Armor => "裝甲",
        Kind::Artillery => "砲兵",
        Kind::Recon => "偵察兵",
        Kind::Engineer => "工兵",
    }
}

fn reason_name(reason: Reason) -> &'static str {
    match reason {
        Reason::OutOfFuel => "用完運算量",
        Reason::Crashed => "中途當掉",
        Reason::StackOverflow => "遞迴太深",
        Reason::TooMuchMemory => "要求太多記憶體",
        Reason::BadOutput => "送出格式錯誤的命令",
        Reason::BadDeployment => "部署不合規則",
    }
}

fn invalid_name(reason: InvalidReason) -> &'static str {
    match reason {
        InvalidReason::UnknownUnit => "單位不存在或已陣亡",
        InvalidReason::DuplicateOrder => "同一單位收到多個命令",
        InvalidReason::EmptyPath => "沒有指定路徑",
        InvalidReason::OffMap => "目標在地圖外",
        InvalidReason::NotAdjacent => "路徑或目標不相鄰",
        InvalidReason::Impassable => "路徑不能通行",
        InvalidReason::TooFar => "距離太遠",
        InvalidReason::OutOfRange => "超出射程",
        InvalidReason::CannotFortify => "工事已到上限",
        InvalidReason::NotEngineer => "只有工兵能架橋",
        InvalidReason::CannotBridge => "這裡不能架橋",
    }
}
