//! 把對戰紀錄存成重播檔，以及驗證重播檔。
use std::{fs, path::Path};

use bot_host::{Failure, MatchRecord};
use game_core::{Map, Order, Side};
use replay::{MAX_BYTES, Mismatch, Reason, Replay};

use crate::{CROSSING, VALLEY, diagnose, read_map, submission};

/// 回傳重播編號。
pub fn save(path: &Path, map: &Map, record: &MatchRecord) -> Result<String, String> {
    let [red, blue] = &record.forces;
    let turns: Vec<[Vec<Order>; 2]> = record.turns.iter().map(|t| t.orders.clone()).collect();
    let forfeits = record
        .forfeits
        .each_ref()
        .map(|f| f.as_ref().map(|f| reason(&f.failure)));
    let replay = Replay::record(map, record.seed, [red, blue], &turns, forfeits)
        .map_err(|e| format!("無法建立重播：{e:?}"))?;
    let file = replay.encode();
    fs::write(path, &file).map_err(|e| format!("無法寫入 {}：{e}", path.display()))?;
    Ok(replay::id(&file))
}

pub fn check(path: &str, map: Option<&str>) -> Result<(), String> {
    let file = submission::read(Path::new(path), MAX_BYTES)?;
    let replay = Replay::decode(&file).map_err(|e| format!("不是完整的重播檔：{e:?}"))?;
    let maps = match map {
        Some(path) => vec![read_map(path)?],
        None => [VALLEY, CROSSING]
            .iter()
            .filter_map(|text| Map::parse(text).ok())
            .collect(),
    };
    let same = maps.iter().find(|m| m.hash() == replay.map_hash);
    let map = same.ok_or("地圖不符。如果不是官方地圖，請用 --map 指定")?;
    let playback = replay.verify(map).map_err(|e| match e {
        Mismatch::Engine(v) => format!(
            "這份重播使用規則版本 {v}，目前是版本 {}",
            game_core::ENGINE_VERSION
        ),
        Mismatch::State(turn) => format!("第 {turn} 回合的雜湊不符，內容被更動過"),
        other => format!("內容和規則不符：{other:?}"),
    })?;
    println!("驗證通過，重播編號：{}", replay::id(&file));
    let [red, blue] = playback.last().scores();
    println!("回合：{}，分數：紅 {red}，藍 {blue}", playback.events.len());
    match playback.winner() {
        Some(Side::Red) => println!("紅方獲勝"),
        Some(Side::Blue) => println!("藍方獲勝"),
        None => println!("平手"),
    }
    diagnose::print_report(&playback);
    diagnose::print_diagnosis(&playback);
    Ok(())
}

pub fn reason(failure: &Failure) -> Reason {
    match failure {
        Failure::OutOfFuel => Reason::OutOfFuel,
        Failure::StackOverflow => Reason::StackOverflow,
        Failure::TooMuchMemory | Failure::TooManyTables => Reason::TooMuchMemory,
        Failure::BadDeployment(_) => Reason::BadDeployment,
        Failure::BadAllocation
        | Failure::OutputTooLarge(_)
        | Failure::OutputOutOfBounds
        | Failure::BadOutput(_) => Reason::BadOutput,
        // 其餘在載入時就會拒絕，不會進入對戰。
        Failure::Crashed(_)
        | Failure::FileTooLarge(_)
        | Failure::InvalidModule(_)
        | Failure::ImportsNotAllowed(_)
        | Failure::MissingExport(_)
        | Failure::WrongExportType(_) => Reason::Crashed,
    }
}
