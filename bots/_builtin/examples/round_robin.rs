//! 內建對手循環賽，每個種子都交換陣營。執行方式：
//! `cargo run --release -p builtin-bots --example round_robin -- 每組種子數`
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use builtin_bots::ALL;
use game_core::*;

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;

#[derive(Clone, Copy, Default)]
struct Tally {
    games: u32,
    /// 列方得分：勝 2、平 1。
    points: u32,
    draws: u32,
    hq: u32,
    turns: u32,
    red: u32,
    blue: u32,
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(25, |s| s.parse().expect("種子數"));
    let maps = MAPS.map(|(name, text)| (name, Map::parse(text).unwrap()));
    let mut jobs = vec![];
    for m in 0..maps.len() {
        for a in 0..ALL.len() {
            for b in a..ALL.len() {
                jobs.extend((0..seeds).map(|seed| (m, a, b, seed)));
            }
        }
    }
    let table = Mutex::new([[[Tally::default(); 5]; 5]; 2]);
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(&(m, a, b, seed)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    for a_side in Side::ALL {
                        let names = match a_side {
                            Side::Red => [ALL[a].0, ALL[b].0],
                            Side::Blue => [ALL[b].0, ALL[a].0],
                        };
                        let game = fight(&maps[m].1, names, seed).game;
                        let won = winner(game.outcome());
                        let points = won.map_or(1, |w| if w == a_side { 2 } else { 0 });
                        let mut table = table.lock().unwrap();
                        for (x, y, points) in [(a, b, points), (b, a, 2 - points)] {
                            let t = &mut table[m][x][y];
                            t.games += 1;
                            t.points += points;
                            t.draws += u32::from(won.is_none());
                            t.hq +=
                                u32::from(matches!(game.outcome(), Some(Outcome::Headquarters(_))));
                            t.turns += game.turns_played();
                            t.red += u32::from(won == Some(Side::Red));
                            t.blue += u32::from(won == Some(Side::Blue));
                            if a == b {
                                break;
                            }
                        }
                    }
                }
            });
        }
    });

    let table = table.into_inner().unwrap();
    println!("每格是列方對欄方的得分率（平手算半場）");
    let mut everywhere = [[(0, 0); 5]; 5];
    for (m, (name, _)) in maps.iter().enumerate() {
        println!("\n{name}\t{}", ALL.map(|(_, n)| n).join("\t"));
        let mut sum = Tally::default();
        for (i, row) in table[m].iter().enumerate() {
            let mut cells = vec![];
            for (j, t) in row.iter().enumerate() {
                cells.push(if i == j {
                    "－".into()
                } else {
                    format!("{:.0}%", f64::from(t.points) * 50.0 / f64::from(t.games))
                });
                everywhere[i][j].0 += t.points;
                everywhere[i][j].1 += t.games * 2;
                if j >= i {
                    sum.games += t.games;
                    sum.draws += t.draws;
                    sum.hq += t.hq;
                    sum.turns += t.turns;
                    sum.red += t.red;
                    sum.blue += t.blue;
                }
            }
            println!("{}\t{}", ALL[i].1, cells.join("\t"));
        }
        println!(
            "共 {} 場，紅 {}、藍 {}、平手 {}；占領總部 {}；平均 {} 回合",
            sum.games,
            sum.red,
            sum.blue,
            sum.draws,
            sum.hq,
            sum.turns / sum.games
        );
    }
    println!();
    for (i, row) in everywhere.iter().enumerate() {
        let lowest = (0..5)
            .filter(|&j| j != i)
            .map(|j| f64::from(row[j].0) * 100.0 / f64::from(row[j].1))
            .fold(100.0, f64::min);
        let warn = if lowest > 65.0 {
            "  ← 需要檢討平衡"
        } else {
            ""
        };
        println!("{} 最差的對戰組合得分率 {lowest:.0}%{warn}", ALL[i].1);
    }
}
