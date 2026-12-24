//! 平衡測試：同一套演算法，讓各種編組互打，找出太強或沒有人用的兵種。執行方式：
//! `cargo run --release -p builtin-bots --example balance -- 編組數 每組種子數`
//!
//! 同時使用參謀與斷糧兩種打法。只用一種的話，看到的可能是演算法的偏好，而不是兵種的強弱。
use std::{
    cell::RefCell,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use bot_abi::{decode_force, decode_orders};
use bot_host::{init_input, turn_input};
use builtin_bots::{Raider, Staff};
use game_core::*;
use wargame_sdk::{Bytes, Commander, Info, Strategy, Turn, deploy};

#[path = "../tests/common/mod.rs"]
mod common;
use common::{MAPS, winner};

type Force = [u8; 5];

thread_local!(static FORCE: RefCell<Vec<Kind>> = const { RefCell::new(vec![]) });

/// 沿用策略 `S` 的打法，但換成指定的編組。
struct With<S>(S);

impl<S: Strategy> Strategy for With<S> {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        let force = FORCE.with_borrow(|f| deploy(info, f));
        (With(S::deploy(info).0), force)
    }
    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        self.0.turn(info, turn)
    }
}

/// 打法的數量，對應 [`bot`]。
const STYLES: usize = 2;

fn bot(style: usize) -> Box<dyn Bytes> {
    match style {
        0 => Box::new(None::<Commander<With<Staff>>>),
        _ => Box::new(None::<Commander<With<Raider>>>),
    }
}

/// 步兵先守總部，其餘輪流排列，前排才不會只有同一兵種。
fn list(force: &Force) -> Vec<Kind> {
    let mut left = *force;
    let mut list = vec![];
    if left[0] > 0 {
        left[0] -= 1;
        list.push(Kind::Infantry);
    }
    while left.iter().any(|&n| n > 0) {
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            if left[i] > 0 {
                left[i] -= 1;
                list.push(kind);
            }
        }
    }
    list
}

fn fight(map: &Map, sides: [(usize, &Force); 2], seed: u64) -> Game {
    let mut bots = sides.map(|(style, _)| bot(style));
    let forces = Side::ALL.map(|s| {
        FORCE.set(list(sides[s.index()].1));
        decode_force(&bots[s.index()].init(&init_input(map, seed, s))).unwrap()
    });
    let mut game = Game::new(map.clone(), [&forces[0], &forces[1]], seed).unwrap();
    while game.outcome().is_none() {
        let orders = Side::ALL
            .map(|s| decode_orders(&bots[s.index()].turn(&turn_input(&game, seed, s))).unwrap());
        game.step([&orders[0], &orders[1]]).unwrap();
    }
    game
}

/// 花光預算（剩下的錢買不起任何單位）的所有編組。
fn all_forces() -> Vec<Force> {
    fn fill(kind: usize, left: u32, force: &mut Force, all: &mut Vec<Force>) {
        if kind == 5 {
            if Kind::ALL.iter().all(|k| k.cost() > left) {
                all.push(*force);
            }
            return;
        }
        let cost = Kind::ALL[kind].cost();
        for n in 0..=left / cost {
            force[kind] = n as u8;
            fill(kind + 1, left - n * cost, force, all);
        }
        force[kind] = 0;
    }
    let mut all = vec![];
    fill(0, BUDGET, &mut [0; 5], &mut all);
    all
}

fn name(force: &Force) -> String {
    let short = ["步", "甲", "砲", "偵", "工"];
    let parts = force.iter().zip(short).filter(|(n, _)| **n > 0);
    parts.map(|(n, s)| format!("{s}{n}")).collect()
}

/// 各兵種占花費的比例。
fn share(force: &Force) -> [f64; 5] {
    let cost = [0, 1, 2, 3, 4].map(|i| f64::from(u32::from(force[i]) * Kind::ALL[i].cost()));
    let total: f64 = cost.iter().sum();
    cost.map(|c| c / total)
}

fn main() {
    let arg = |n, or: usize| std::env::args().nth(n).map_or(or, |s| s.parse().unwrap());
    let (count, seeds) = (arg(1, 40), arg(2, 1));
    let maps = MAPS.map(|(name, text)| (name, Map::parse(text).unwrap()));
    // 單一兵種為主的編組一定要在，其餘從所有編組裡固定間隔抽樣（每次相同）。
    // 花費改變時，先刪到買得起，再用步兵、工兵、偵察補滿。
    let fit = |mut f: Force| {
        let cost =
            |f: &Force| -> u32 { (0..5).map(|i| u32::from(f[i]) * Kind::ALL[i].cost()).sum() };
        while cost(&f) > BUDGET {
            let most = (0..5).max_by_key(|&i| f[i]).unwrap();
            f[most] -= 1;
        }
        for k in [0, 4, 3] {
            while cost(&f) + Kind::ALL[k].cost() <= BUDGET {
                f[k] += 1;
            }
        }
        f
    };
    let mut forces: Vec<Force> = vec![];
    for pattern in [
        [12, 0, 0, 0, 0],
        [1, 6, 0, 0, 0],
        [4, 0, 5, 0, 0],
        [4, 3, 1, 1, 0],
        [6, 0, 3, 0, 1],
        [4, 4, 0, 1, 0],
        [6, 3, 0, 0, 0],
        [2, 2, 4, 0, 0],
        [5, 2, 0, 3, 1],
        [1, 0, 7, 0, 0],
    ] {
        let force = fit(pattern);
        if !forces.contains(&force) {
            forces.push(force);
        }
    }
    let all = all_forces();
    let mut dice = 88_172_645_463_325_252u64;
    while forces.len() < count {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        let pick = all[(dice % all.len() as u64) as usize];
        if !forces.contains(&pick) {
            forces.push(pick);
        }
    }
    let n = forces.len();
    let mut jobs = vec![];
    for style in 0..STYLES {
        for m in 0..maps.len() {
            for a in 0..n {
                for b in a..n {
                    for seed in 0..seeds as u64 {
                        jobs.push((style, m, [a, b], seed));
                        if a != b {
                            jobs.push((style, m, [b, a], seed));
                        }
                    }
                }
            }
        }
    }
    // 每張地圖的得分：勝 1、平 0.5。
    let points = Mutex::new(vec![vec![vec![(0.0, 0.0); n]; n]; maps.len()]);
    let stats = Mutex::new([[0u32; 5]; 2]);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            scope.spawn(|| {
                while let Some(&(style, m, [r, b], seed)) =
                    jobs.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let sides = [(style, &forces[r]), (style, &forces[b])];
                    let game = fight(&maps[m].1, sides, seed);
                    let won = winner(game.outcome());
                    let mut s = stats.lock().unwrap();
                    s[m][0] += u32::from(won == Some(Side::Red));
                    s[m][1] += u32::from(won == Some(Side::Blue));
                    s[m][2] += u32::from(won.is_none());
                    let hq = matches!(game.outcome(), Some(Outcome::Headquarters(_)));
                    s[m][3] += u32::from(hq);
                    s[m][4] += game.turns_played();
                    let red = match won {
                        Some(Side::Red) => 1.0,
                        Some(Side::Blue) => 0.0,
                        None => 0.5,
                    };
                    let mut p = points.lock().unwrap();
                    for (x, y, v) in [(r, b, red), (b, r, 1.0 - red)] {
                        p[m][x][y].0 += v;
                        p[m][x][y].1 += 1.0;
                    }
                }
            });
        }
    });
    let points = points.into_inner().unwrap();
    let rate = |m: Option<usize>, a: usize, b: usize| {
        let (mut won, mut games) = (0.0, 0.0);
        for (i, p) in points.iter().enumerate() {
            if m.is_none_or(|m| m == i) {
                won += p[a][b].0;
                games += p[a][b].1;
            }
        }
        if a == b { 0.5 } else { won / games }
    };
    for (s, (name, _)) in stats.into_inner().unwrap().iter().zip(&maps) {
        let games = s[0] + s[1] + s[2];
        println!(
            "{name}：{games} 場，紅方勝率 {:.1}%，平手 {:.1}%，占領總部 {:.0}%，平均 {} 回合",
            f64::from(s[0]) * 100.0 / f64::from(s[0] + s[1]),
            f64::from(s[2]) * 100.0 / f64::from(games),
            f64::from(s[3]) * 100.0 / f64::from(games),
            s[4] / games
        );
    }
    for (title, m) in [("河谷", Some(0)), ("渡口", Some(1)), ("兩圖", None)] {
        // 以複製者動態求出「高手會怎麼選」：贏得多的編組越來越多人用。
        let mut mix = vec![1.0 / n as f64; n];
        let mut average = vec![0.0; n];
        for _ in 0..20_000 {
            let score: Vec<f64> = (0..n)
                .map(|a| (0..n).map(|b| mix[b] * rate(m, a, b)).sum())
                .collect();
            let total: f64 = (0..n).map(|a| mix[a] * (score[a] * 0.2).exp()).sum();
            for a in 0..n {
                mix[a] *= (score[a] * 0.2).exp() / total;
                average[a] += mix[a] / 20_000.0;
            }
        }
        let mut used = [0.0; 5];
        for a in 0..n {
            for (k, s) in share(&forces[a]).into_iter().enumerate() {
                used[k] += average[a] * s;
            }
        }
        // 平均得分率前四分之一的編組。
        let mean = |a: usize| {
            (0..n)
                .filter(|&b| b != a)
                .map(|b| rate(m, a, b))
                .sum::<f64>()
                / (n - 1) as f64
        };
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| mean(b).total_cmp(&mean(a)));
        let quarter = n.div_ceil(4);
        let mut top = [0.0; 5];
        for &a in &order[..quarter] {
            for (k, s) in share(&forces[a]).into_iter().enumerate() {
                top[k] += s / quarter as f64;
            }
        }
        let show = |v: [f64; 5]| v.map(|x| format!("{:3.0}%", x * 100.0)).join(" ");
        println!("\n{title}　　　　　　　步　 甲　 砲　 偵　 工");
        println!("前四分之一的花費：{}", show(top));
        println!("理想組合的花費：　{}", show(used));
        for &a in order[..6].iter().chain(&order[n - 2..]) {
            let worst = (0..n)
                .min_by(|&x, &y| rate(m, a, x).total_cmp(&rate(m, a, y)))
                .unwrap();
            println!(
                "  {} 平均 {:.0}%，最差對 {} {:.0}%，採用 {:.0}%",
                name(&forces[a]),
                mean(a) * 100.0,
                name(&forces[worst]),
                rate(m, a, worst) * 100.0,
                average[a] * 100.0
            );
        }
        let singles: Vec<String> = [0, 1, 2]
            .map(|a| format!("{} {:.0}%", name(&forces[a]), mean(a) * 100.0))
            .into();
        println!("  單一兵種：{}", singles.join("、"));
    }
}
