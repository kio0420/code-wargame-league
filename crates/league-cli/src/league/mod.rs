//! 每日比賽。`play` 執行指揮官，只留下重播；`verify` 不執行指揮官，由重播重算所有結果，
//! 再產生網站資料。兩者各自算出同一份賽程，所以 `play` 的環境就算被攻破，也不能更改場次、
//! 種子、規則或計分。
mod analysis;
mod rating;
mod schedule;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use bot_host::{Commander, PlayError, Sandbox, play as fight};
use game_core::{ENGINE_VERSION, Map};
use replay::{MAX_BYTES, Replay};
use serde::{Deserialize, Serialize};

use crate::{
    BUILTIN,
    diagnose::MAPS,
    parallel, project, recording,
    review::{self, Entry},
    submission,
};
use analysis::{Award, Played};
use schedule::{Match, Seeds, tournament};

/// GitHub 帳號不能有連續的連字號，所以不會和玩家重複。
const BUILTIN_PREFIX: &str = "builtin--";
/// 機器造成的問題最多重跑幾次。
const ATTEMPTS: usize = 3;
/// 所有人合計能用的執行時間，再乘上處理器核心數。要遠低於 `league.yml` 的工作時限。
const DAILY_TIME: Duration = Duration::from_secs(3 * 60 * 60);
/// 作廢場次超過這個百分比時，整天不公布。
const MAX_VOID_PERCENT: usize = 5;
const MAX_ENTRANTS_FILE: usize = 64 * 1024;
const MAX_DAY_FILE: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Season {
    season: u32,
    name: String,
    engine: u32,
}

#[derive(Serialize, Deserialize)]
struct Player {
    id: String,
    name: String,
    builtin: bool,
    language: String,
    wasm: String,
}

/// 一個人在排行榜上的一列。
#[derive(Serialize, Deserialize)]
struct Row {
    player: usize,
    rating: i32,
    error: i32,
    clear: bool,
    won: u32,
    drawn: u32,
    lost: u32,
}

#[derive(Serialize, Deserialize)]
struct Ranking {
    /// `all` 或地圖名稱。
    map: String,
    rows: Vec<Row>,
}

/// 一天的完整結果，也是賽季封存的內容。
#[derive(Serialize, Deserialize)]
struct Day {
    date: String,
    season: u32,
    season_name: String,
    commit: String,
    engine: u32,
    players: Vec<Player>,
    /// 沒有通過檢查，或執行時間過長而沒出賽的資料夾。
    excluded: Vec<String>,
    /// 因機器問題作廢的場數。
    void: usize,
    rankings: Vec<Ranking>,
    best: Option<usize>,
    awards: Vec<Award>,
    games: Vec<Played>,
}

/// 每一天的摘要，用來顯示名次與版本變化。
#[derive(Serialize)]
struct Index {
    days: Vec<Summary>,
}

#[derive(Serialize)]
struct Summary {
    date: String,
    rows: Vec<SummaryRow>,
}

#[derive(Serialize)]
struct SummaryRow {
    id: String,
    rating: i32,
    wasm: String,
}

struct Event {
    date: String,
    commit: String,
    season: Season,
    maps: Vec<(&'static str, Map)>,
}

impl Event {
    fn new(date: &str) -> Result<Self, String> {
        if !is_date(date) {
            return Err("--date 必須是 2027-01-31 這種格式".into());
        }
        let path = project::root()?.join("seasons/current.toml");
        let text = fs::read_to_string(path).map_err(|e| format!("無法讀取賽季設定：{e}"))?;
        let season: Season = toml::from_str(&text).map_err(|e| format!("賽季設定有誤：{e}"))?;
        if season.engine != ENGINE_VERSION {
            return Err(format!(
                "這一季使用規則版本 {}，目前是 {ENGINE_VERSION}。規則改變後要開始新的賽季",
                season.engine
            ));
        }
        let maps = MAPS
            .iter()
            .map(|m| Ok((m.1, Map::parse(m.2).map_err(|e| format!("{}：{e:?}", m.0))?)))
            .collect::<Result<_, String>>()?;
        Ok(Event {
            date: date.into(),
            commit: review::commit("HEAD")?,
            season,
            maps,
        })
    }

    fn seeds(&self) -> Seeds {
        Seeds::new(
            &self.commit,
            &format!("s{}-{}", self.season.season, self.date),
        )
    }
}

fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

fn builtin_ids() -> impl Iterator<Item = String> {
    BUILTIN
        .iter()
        .map(|b| format!("{BUILTIN_PREFIX}{}", b.name))
}

/// 執行所有場次，把參賽名單與重播寫進 `out`。
pub fn play(date: &str, out: &Path) -> Result<(), String> {
    let event = Event::new(date)?;
    let sandbox = Sandbox::new().map_err(|e| e.0)?;
    let names = review::folders(&event.commit)?;
    let (mut ids, mut commanders): (Vec<String>, Vec<Commander>) = (vec![], vec![]);
    for name in &names {
        let loaded = Entry::checked(&event.commit, &names, name, true).and_then(|entry| {
            let wasm =
                submission::read(&entry.folder().join("bot.wasm"), bot_host::MAX_WASM_BYTES)?;
            sandbox.load(&wasm).map_err(|e| e.to_string())
        });
        match loaded {
            Ok(commander) => {
                ids.push(name.clone());
                commanders.push(commander);
            }
            Err(why) => println!("{} 沒有出賽：{why}", bot_host::clean(name)),
        }
    }
    for (id, b) in builtin_ids().zip(&BUILTIN) {
        ids.push(id);
        commanders.push(sandbox.load(b.wasm).map_err(|e| e.to_string())?);
    }

    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
    let field = Field {
        sandbox: &sandbox,
        maps: &event.maps,
        seeds: event.seeds(),
        budget: DAILY_TIME * cores / ids.len() as u32,
    };
    let (played, total) = field.compete(ids, commanders, &out.join("replays"))?;
    write(&out.join("entrants.json"), &played)?;
    println!("{} 支指揮官，共 {total} 場", played.len());
    Ok(())
}

struct Field<'a> {
    sandbox: &'a Sandbox,
    maps: &'a [(&'static str, Map)],
    seeds: Seeds,
    /// 每位參賽者一天能用的執行時間。
    budget: Duration,
}

impl Field<'_> {
    /// 打完整個賽事，回傳實際出賽的名單與場數。
    ///
    /// fuel 已經讓每場都很快，這裡防範的是還沒發現的慢指令：任何人超過時間額度就取消當天資格，
    /// 其他人重排賽程，已經打過的場次直接沿用，所以沒有人能拖垮整天的比賽。
    fn compete(
        &self,
        mut ids: Vec<String>,
        mut commanders: Vec<Commander>,
        replays: &Path,
    ) -> Result<(Vec<String>, usize), String> {
        // 內建對手一定要出賽，所以不受限制。
        let too_slow = |id: &str, c: &Commander| {
            let limited = !id.starts_with(BUILTIN_PREFIX);
            limited && (c.time_spent() > self.budget || c.timeouts() >= ATTEMPTS as u32)
        };
        let work = replays.with_extension("tmp");
        for folder in [replays, &work] {
            fs::create_dir_all(folder).map_err(|e| format!("無法建立資料夾：{e}"))?;
        }
        let done = Mutex::new(HashMap::new());
        loop {
            let one = |m: &Match| -> Result<(Match, PathBuf, schedule::Winner), String> {
                let [red, blue] = m.sides.map(|i| &*ids[i]);
                // 帳號只含英數與連字號，可以當檔名。
                let file = work.join(format!("{red}_{blue}_{}_{}.cwr", m.map, m.seed));
                let lock = || done.lock().map_err(|_| "對戰執行緒當掉");
                if let Some(&winner) = lock()?.get(&file) {
                    return Ok((*m, file, winner));
                }
                let mut winner = None;
                if !m.sides.iter().any(|&i| too_slow(&ids[i], &commanders[i])) {
                    winner = self.fight(m, m.sides.map(|i| &commanders[i]), &file)?;
                    lock()?.insert(file.clone(), winner);
                }
                Ok((*m, file, winner))
            };
            let mut all = vec![];
            tournament(&ids, self.maps.len(), &self.seeds, |matches| {
                if ids.iter().zip(&commanders).any(|(id, c)| too_slow(id, c)) {
                    // 反正要重排，剩下的不必打。
                    return Ok(vec![None; matches.len()]);
                }
                let results = parallel::map(matches, one)?;
                let results: Vec<_> = results.into_iter().collect::<Result<_, String>>()?;
                let winners = results.iter().map(|r| r.2).collect();
                all.extend(results);
                Ok(winners)
            })?;

            let slow: Vec<bool> = ids
                .iter()
                .zip(&commanders)
                .map(|(id, c)| too_slow(id, c))
                .collect();
            if slow.contains(&true) {
                for (id, _) in ids.iter().zip(&slow).filter(|(_, slow)| **slow) {
                    println!("{id} 執行時間過長，取消今天的資格");
                }
                let mut keep = slow.iter().map(|slow| !slow);
                ids.retain(|_| keep.next().unwrap_or(false));
                let mut keep = slow.iter().map(|slow| !slow);
                commanders.retain(|_| keep.next().unwrap_or(false));
                continue;
            }
            for (m, file, winner) in &all {
                if winner.is_some() {
                    fs::rename(file, replays.join(format!("{}.cwr", m.number)))
                        .map_err(|e| format!("無法寫入重播：{e}"))?;
                }
            }
            fs::remove_dir_all(&work).map_err(|e| format!("無法清除暫存檔：{e}"))?;
            return Ok((ids, all.len()));
        }
    }

    fn fight(
        &self,
        m: &Match,
        bots: [&Commander; 2],
        file: &Path,
    ) -> Result<schedule::Winner, String> {
        let map = &self.maps[m.map].1;
        for _ in 0..ATTEMPTS {
            match fight(self.sandbox, map, bots, m.seed.into()) {
                Ok(record) => {
                    recording::save(file, map, &record)?;
                    return Ok(Some(record.winner));
                }
                Err(PlayError::Infra(why)) => println!("第 {} 場作廢重跑：{}", m.number, why.0),
                Err(PlayError::BadMap) => return Err("地圖不能用於程式對戰".into()),
            }
        }
        Ok(None)
    }
}

/// 由 `input` 的重播重算結果，把網站資料寫進 `site`。`past` 是這一季之前的每日結果。
pub fn verify(date: &str, input: &Path, site: &Path, past: Option<&Path>) -> Result<(), String> {
    let event = Event::new(date)?;
    let listed = submission::read(&input.join("entrants.json"), MAX_ENTRANTS_FILE)?;
    let listed: Vec<String> =
        serde_json::from_slice(&listed).map_err(|e| format!("參賽名單有誤：{e}"))?;
    let (players, excluded) = players(&event, &listed)?;
    let ids: Vec<String> = players.iter().map(|p| p.id.clone()).collect();

    let replays = site.join("replays");
    let league = site.join("league");
    for folder in [&replays, &league] {
        fs::create_dir_all(folder).map_err(|e| format!("無法建立資料夾：{e}"))?;
    }
    let (mut games, mut total) = (vec![], 0);
    tournament(&ids, event.maps.len(), &event.seeds(), |matches| {
        total += matches.len();
        let results: Vec<Option<Played>> =
            parallel::map(matches, |m| recount(&event, m, input, &replays))?
                .into_iter()
                .collect::<Result<_, _>>()?;
        let winners = results.iter().map(|r| r.as_ref().map(Played::winner));
        let winners = winners.collect();
        games.extend(results.into_iter().flatten());
        Ok(winners)
    })?;
    let void = total - games.len();
    if void * 100 > total * MAX_VOID_PERCENT {
        return Err(format!("{total} 場裡有 {void} 場作廢，今天的結果不公布"));
    }

    let maps = std::iter::once("all").chain(event.maps.iter().map(|m| m.0));
    let rankings: Vec<Ranking> = maps
        .map(|map| Ranking {
            map: map.into(),
            rows: rank(&games, players.len(), map),
        })
        .collect();
    let order: Vec<usize> = rankings[0].rows.iter().map(|r| r.player).collect();
    let day = Day {
        date: event.date.clone(),
        season: event.season.season,
        season_name: event.season.name.clone(),
        commit: event.commit.clone(),
        engine: ENGINE_VERSION,
        best: analysis::best(&games),
        awards: analysis::awards(&games, &order, |p| players[p].builtin),
        players,
        excluded,
        void,
        rankings,
        games,
    };
    print_ranking(&day);

    let mut days = match past {
        Some(folder) => earlier(folder, &event)?,
        None => vec![],
    };
    days.push(day);
    days.sort_by(|a, b| a.date.cmp(&b.date));
    for day in &days {
        write(&league.join(format!("{}.json", day.date)), day)?;
    }
    let days = days.iter().map(summary).collect();
    write(&league.join("index.json"), &Index { days })
}

/// 核對名單。壞掉的資料夾可以缺席，但不能多出不合格的人，也不能缺少內建對手。
fn players(event: &Event, listed: &[String]) -> Result<(Vec<Player>, Vec<String>), String> {
    let names = review::folders(&event.commit)?;
    let (mut players, mut excluded) = (vec![], vec![]);
    for name in &names {
        if !listed.contains(name) {
            excluded.push(bot_host::clean(name));
            continue;
        }
        // 不編譯 WASM，這個環境完全不碰指揮官的程式。
        let entry = Entry::checked(&event.commit, &names, name, false)?;
        players.push(Player {
            id: name.clone(),
            name: entry.manifest.display_name.clone(),
            builtin: false,
            language: entry.manifest.language.clone(),
            wasm: entry.manifest.wasm_sha256.to_ascii_lowercase(),
        });
    }
    players.extend(builtin_ids().zip(&BUILTIN).map(|(id, b)| Player {
        id,
        name: b.title().into(),
        builtin: true,
        language: "rust".into(),
        wasm: submission::sha256(b.wasm),
    }));
    if !players.iter().map(|p| &p.id).eq(listed) {
        return Err("參賽名單和主分支不符".into());
    }
    Ok((players, excluded))
}

/// 驗證一場的重播並重算結果。沒有檔案就是作廢。
fn recount(
    event: &Event,
    m: &Match,
    input: &Path,
    replays: &Path,
) -> Result<Option<Played>, String> {
    let path: PathBuf = input.join(format!("replays/{}.cwr", m.number));
    if fs::symlink_metadata(&path).is_err() {
        return Ok(None);
    }
    let bad = |why: String| format!("第 {} 場的重播不可信：{why}", m.number);
    let file = submission::read(&path, MAX_BYTES)?;
    let replay = Replay::decode(&file).map_err(|e| bad(format!("{e:?}")))?;
    let (name, map) = &event.maps[m.map];
    if replay.seed != u64::from(m.seed) {
        return Err(bad("種子不符".into()));
    }
    let playback = replay.verify(map).map_err(|e| bad(format!("{e:?}")))?;
    let id = replay::id(&file);
    fs::write(replays.join(format!("{id}.cwr")), &file)
        .map_err(|e| format!("無法寫入重播：{e}"))?;
    Ok(Some(Played::new(m, name, id, &playback)))
}

fn rank(games: &[Played], players: usize, map: &str) -> Vec<Row> {
    let mut points = vec![vec![0.0; players]; players];
    let mut records = vec![[0u32; 3]; players];
    for g in games.iter().filter(|g| map == "all" || g.map == map) {
        for side in 0..2 {
            let (me, other) = (g.sides[side], g.sides[1 - side]);
            // 勝、平、負。
            let result = g.winner.map_or(1, |w| if w == side { 0 } else { 2 });
            records[me][result] += 1;
            points[me][other] += [1.0, 0.5, 0.0][result];
        }
    }
    rating::rate(&points)
        .into_iter()
        .map(|r| {
            let [won, drawn, lost] = records[r.player];
            Row {
                player: r.player,
                rating: r.rating,
                error: r.error,
                clear: r.clear,
                won,
                drawn,
                lost,
            }
        })
        .collect()
}

/// 同一季、同一規則版本的舊結果。
fn earlier(folder: &Path, event: &Event) -> Result<Vec<Day>, String> {
    let mut days = vec![];
    for file in fs::read_dir(folder).map_err(|e| format!("無法讀取舊結果：{e}"))? {
        let path = file.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(date) = name.strip_suffix(".json").filter(|d| is_date(d)) else {
            continue;
        };
        let bytes = submission::read(&path, MAX_DAY_FILE)?;
        let day: Day = serde_json::from_slice(&bytes).map_err(|e| format!("{name} 有誤：{e}"))?;
        let same = (day.season, day.engine) == (event.season.season, ENGINE_VERSION);
        if day.date == date && same && day.date != event.date {
            days.push(day);
        }
    }
    Ok(days)
}

fn summary(day: &Day) -> Summary {
    let rows = day.rankings.first().map_or(&[][..], |r| &r.rows);
    let row = |r: &Row| {
        let player = &day.players[r.player];
        SummaryRow {
            id: player.id.clone(),
            rating: r.rating,
            wasm: player.wasm.clone(),
        }
    };
    Summary {
        date: day.date.clone(),
        rows: rows.iter().map(row).collect(),
    }
}

fn print_ranking(day: &Day) {
    println!(
        "{} {}，{} 場，作廢 {} 場\n",
        day.season_name,
        day.date,
        day.games.len(),
        day.void
    );
    for (n, r) in (1..).zip(&day.rankings[0].rows) {
        println!(
            "{n}. {} {} ± {}，{} 勝 {} 平 {} 負{}",
            day.players[r.player].name,
            r.rating,
            r.error,
            r.won,
            r.drawn,
            r.lost,
            if r.clear {
                "，明顯強於下一名"
            } else {
                ""
            }
        );
    }
}

fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| format!("無法寫入 {}：{e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每回合都用光 fuel 的指揮官。
    const SLOW: &str = r#"(module (memory (export "memory") 1)
        (func (export "alloc") (param i32) (result i32) (i32.const 0))
        (func (export "init") (param i32 i32) (result i64) (loop $l (br $l)) unreachable)
        (func (export "turn") (param i32 i32) (result i64) (i64.const 0)))"#;

    #[test]
    fn slow_commanders_cannot_hold_up_the_day() {
        let sandbox = Sandbox::new().unwrap();
        let maps: Vec<_> = MAPS
            .iter()
            .map(|m| (m.1, Map::parse(m.2).unwrap()))
            .collect();
        let run = |names: &[&str], budget| {
            let out = std::env::temp_dir().join(format!(
                "compete-{}-{}",
                std::process::id(),
                names.len()
            ));
            let _ = fs::remove_dir_all(&out);
            let load = |name: &&str| {
                let builtin = name.strip_prefix(BUILTIN_PREFIX);
                match BUILTIN.iter().find(|b| Some(b.name) == builtin) {
                    Some(b) => sandbox.load(b.wasm).unwrap(),
                    None => sandbox.load(&wat::parse_str(SLOW).unwrap()).unwrap(),
                }
            };
            let field = Field {
                sandbox: &sandbox,
                maps: &maps,
                seeds: Seeds::new("abc", "s0-2027-01-31"),
                budget,
            };
            let ids = names.iter().map(|n| n.to_string()).collect();
            let played = field
                .compete(ids, names.iter().map(load).collect(), &out)
                .unwrap();
            let files: Vec<Vec<u8>> = (0..played.1)
                .map(|n| fs::read(out.join(format!("{n}.cwr"))).unwrap())
                .collect();
            assert_eq!(fs::read_dir(&out).unwrap().count(), files.len());
            assert!(!out.with_extension("tmp").exists());
            fs::remove_dir_all(&out).unwrap();
            (played.0, files)
        };
        let builtin = ["builtin--recruit", "builtin--charge"];
        let all = ["slow", builtin[0], builtin[1]];
        // 額度足夠時照常判負；超過就取消資格，其他人的結果和它沒參賽時完全相同。
        let (ids, files) = run(&all, Duration::from_secs(3600));
        assert_eq!((ids.len(), files.len()), (3, 24));
        let clean = run(&builtin, Duration::from_secs(3600));
        assert_eq!(run(&all, Duration::from_millis(1)), clean);
    }
}
