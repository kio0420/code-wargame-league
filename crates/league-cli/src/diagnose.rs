//! 給作者的診斷：單場的失誤與運算量，以及對每種內建對手的勝率。
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use bot_host::{MatchRecord, Sandbox, TURN_FUEL, play};
use game_core::{Map, Order, Side};
use replay::{Diagnosis, Playback, Report};

use crate::{BUILTIN, CROSSING, VALLEY, load, play_error, recording::reason};

const STYLES: [&str; 3] = ["進攻型", "防守型", "其他"];

/// 運算量超過上限的這個百分比時提醒作者。
const FUEL_WARNING: u64 = 80;
const MAX_SEEDS: u64 = 100;
const MAPS: [(&str, &str, &str); 2] = [("河谷", "valley", VALLEY), ("渡口", "crossing", CROSSING)];

/// 用完整的命令重算，所以包含重播檔會捨去的無效命令。
fn playback(map: &Map, record: &MatchRecord) -> Result<Playback, String> {
    let [red, blue] = &record.forces;
    let turns: Vec<[Vec<Order>; 2]> = record.turns.iter().map(|t| t.orders.clone()).collect();
    let forfeits = record
        .forfeits
        .each_ref()
        .map(|f| f.as_ref().map(|f| reason(&f.failure)));
    Playback::run(map, record.seed, [red, blue], &turns, forfeits)
        .map_err(|e| format!("無法重算對戰：{e:?}"))
}

pub fn print_report(playback: &Playback) {
    let report = Report::new(playback);
    println!("\n戰報\n{}", report.headline);
    for m in report.moments {
        println!("- {}", m.text);
    }
}

pub fn print_diagnosis(playback: &Playback) {
    for side in Side::ALL {
        println!("\n{}診斷", ["紅方", "藍方"][side.index()]);
        for line in Diagnosis::new(playback, side).lines(true) {
            println!("- {line}");
        }
    }
}

/// `wargame run --report`。
pub fn one(map: &Map, record: &MatchRecord) -> Result<(), String> {
    let playback = playback(map, record)?;
    print_report(&playback);
    print_diagnosis(&playback);
    println!();
    for side in Side::ALL {
        let fuel: Vec<u64> = record.turns.iter().map(|t| t.fuel[side.index()]).collect();
        println!("{}{}", ["紅方", "藍方"][side.index()], fuel_line(&fuel));
    }
    Ok(())
}

fn percent(fuel: u64) -> u64 {
    fuel * 100 / TURN_FUEL
}

fn fuel_line(fuel: &[u64]) -> String {
    let Some((turn, most)) = (1..).zip(fuel).max_by_key(|f| f.1) else {
        return "運算量：沒有完成任何回合".into();
    };
    let average = fuel.iter().sum::<u64>() / fuel.len() as u64;
    let high = fuel.iter().filter(|&&f| percent(f) >= FUEL_WARNING);
    format!(
        "運算量：平均 {}%，最高 {}%（第 {turn} 回合），超過 {FUEL_WARNING}% 的有 {} 回合",
        percent(average),
        percent(*most),
        high.count()
    )
}

#[derive(Clone, Copy, Default)]
struct Score {
    won: u32,
    drawn: u32,
    lost: u32,
}

impl Score {
    fn add(&mut self, other: Score) {
        self.won += other.won;
        self.drawn += other.drawn;
        self.lost += other.lost;
    }

    fn line(self) -> String {
        let games = (self.won + self.drawn + self.lost).max(1);
        // 平手算半場。
        let rate = (self.won * 2 + self.drawn) * 50 / games;
        format!(
            "{} 勝 {} 平 {} 負，得分率 {rate}%",
            self.won, self.drawn, self.lost
        )
    }
}

struct Job {
    map: usize,
    enemy: usize,
    side: Side,
    seed: u64,
}

struct Outcome {
    score: Score,
    diagnosis: Diagnosis,
    most_fuel: u64,
    failure: Option<String>,
}

/// `wargame diagnose`：和每個內建對手在兩張地圖上交換陣營對戰。
/// `label` 是印出重跑指令時使用的路徑。回傳自己的程式失敗了幾場。
pub fn many(path: &str, label: &str, seeds: u64) -> Result<usize, String> {
    if !(1..=MAX_SEEDS).contains(&seeds) {
        return Err(format!("--seeds 必須在 1 到 {MAX_SEEDS} 之間"));
    }
    let sandbox = Sandbox::new().map_err(|e| e.0)?;
    let me = load(&sandbox, path)?;
    let enemies = BUILTIN
        .iter()
        .map(|b| load(&sandbox, &format!("builtin:{}", b.name)))
        .collect::<Result<Vec<_>, _>>()?;
    let maps = MAPS
        .iter()
        .map(|m| Map::parse(m.2).map_err(|e| format!("內建地圖有誤：{e:?}")))
        .collect::<Result<Vec<_>, _>>()?;
    let mut jobs = vec![];
    for enemy in 0..enemies.len() {
        for map in 0..maps.len() {
            for seed in 1..=seeds {
                jobs.extend(Side::ALL.map(|side| Job {
                    map,
                    enemy,
                    side,
                    seed,
                }));
            }
        }
    }

    let fight = |job: &Job| -> Result<Outcome, String> {
        let mut bots = [&me, &enemies[job.enemy]];
        if job.side == Side::Blue {
            bots.swap(0, 1);
        }
        let record = play(&sandbox, &maps[job.map], bots, job.seed).map_err(play_error)?;
        let me = job.side.index();
        Ok(Outcome {
            score: Score {
                won: u32::from(record.winner == Some(job.side)),
                drawn: u32::from(record.winner.is_none()),
                lost: u32::from(record.winner == Some(job.side.enemy())),
            },
            diagnosis: Diagnosis::new(&playback(&maps[job.map], &record)?, job.side),
            most_fuel: record.turns.iter().map(|t| t.fuel[me]).max().unwrap_or(0),
            failure: record.forfeits[me]
                .as_ref()
                .map(|f| format!("第 {} 回合{}", f.turn, f.failure)),
        })
    };
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![]);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let worker = || {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(n) else { break };
                    let result = fight(job);
                    if let Ok(mut results) = results.lock() {
                        results.push((n, result));
                    }
                }
            };
            let worker = std::thread::Builder::new()
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, worker);
            // 開不了更多執行緒時，其他執行緒會做完；一個都沒有則由下面檢查。
            if worker.is_err() {
                break;
            }
        }
    });
    let mut results = results.into_inner().map_err(|_| "對戰執行緒當掉")?;
    if results.len() != jobs.len() {
        return Err("有場次沒有完成，請重跑".into());
    }
    results.sort_by_key(|r| r.0);

    let mut scores = vec![Score::default(); enemies.len()];
    let mut total = Diagnosis::default();
    let (mut most_fuel, mut failures, mut lost) = (0, vec![], vec![]);
    for (n, result) in results {
        let job = &jobs[n];
        let r = result?;
        scores[job.enemy].add(r.score);
        total.add(&r.diagnosis);
        most_fuel = most_fuel.max(r.most_fuel);
        let enemy = format!("builtin:{}", BUILTIN[job.enemy].name);
        let bots = match job.side {
            Side::Red => format!("{label} {enemy}"),
            Side::Blue => format!("{enemy} {label}"),
        };
        let map = MAPS[job.map].1;
        let command = format!(
            "cargo wargame run {bots} --map maps/{map}.txt --seed {}",
            job.seed
        );
        if let Some(why) = r.failure {
            failures.push(format!("{why}\n  {command}"));
        } else if r.score.lost > 0 {
            lost.push(command);
        }
    }

    println!(
        "共 {} 場：{}各 {seeds} 個種子，每個種子交換陣營\n\n勝率",
        jobs.len(),
        MAPS.map(|m| m.0).join("、")
    );
    for style in STYLES {
        let of_style = || {
            BUILTIN
                .iter()
                .zip(&scores)
                .filter(|(b, _)| b.style == style)
        };
        let mut sum = Score::default();
        of_style().for_each(|(_, s)| sum.add(*s));
        println!("對{style}對手：{}", sum.line());
        for (b, score) in of_style() {
            println!("- {}：{}", b.title(), score.line());
        }
    }
    println!("\n全部場次合計");
    for line in total.lines(false) {
        println!("- {line}");
    }
    println!("- 單回合運算量最高 {}%", percent(most_fuel));
    if !failures.is_empty() {
        println!("\n程式失敗而判負 {} 場", failures.len());
        for f in failures.iter().take(3) {
            println!("- {f}");
        }
    }
    if !lost.is_empty() {
        println!("\n輸掉的場次，加上 --report 看戰報，或加上 --replay lost.cwr 存下重播：");
        for command in lost.iter().take(3) {
            println!("  {command}");
        }
    }
    Ok(failures.len())
}
