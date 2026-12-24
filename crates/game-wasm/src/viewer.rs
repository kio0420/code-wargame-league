//! 重播播放器：載入時重算並驗證整場，之後可以跳到任何回合、切換視角。
use game_core::*;
use replay::{Diagnosis, Error, Mismatch, Playback, Reason, Replay, Report};
use serde::Deserialize;
use serde_json::{Value, json};
use wargame_sdk::{INFLUENCE_RANGE, power};

use crate::api::{Cell, cell, cells, describe_map, outcome, parse_map, report, side, snapshot};

#[derive(Deserialize)]
pub struct NamedMap {
    id: String,
    map: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    All,
    Red,
    Blue,
}

impl View {
    fn side(self) -> Option<Side> {
        match self {
            View::All => None,
            View::Red => Some(Side::Red),
            View::Blue => Some(Side::Blue),
        }
    }
}

/// `file` 是十六進位文字。`maps` 是網站有的地圖，用雜湊找出這場用的是哪一張。
pub fn open(file: &str, maps: &[NamedMap]) -> Result<(Playback, Value), String> {
    let file = from_hex(file).ok_or("檔案內容不是十六進位文字")?;
    let replay = Replay::decode(&file).map_err(|e| match e {
        Error::TooLarge | Error::NotAReplay => "這不是重播檔。".to_string(),
        Error::UnsupportedVersion(v) => format!("這份重播使用較新的格式（版本 {v}），請更新網頁。"),
        Error::Damaged => "重播檔已損壞。".into(),
    })?;
    let mut found = None;
    for m in maps {
        let map = parse_map(&m.map)?;
        if map.hash() == replay.map_hash {
            found = Some((&m.id, map));
        }
    }
    let (name, map) = match found {
        Some(found) => found,
        // 先檢查版本：舊版規則的地圖也可能不同。
        None if replay.engine_version != ENGINE_VERSION => {
            return Err(mismatch(Mismatch::Engine(replay.engine_version)));
        }
        None => return Err(mismatch(Mismatch::Map)),
    };
    let playback = replay.verify(&map).map_err(mismatch)?;
    let turns: Vec<Value> = playback
        .games
        .iter()
        .enumerate()
        .map(|(n, game)| {
            let events = n.checked_sub(1).map_or(&[][..], |i| &playback.events[i]);
            let lost = |s| {
                let hit = |e: &&Event| matches!(e, Event::Destroyed { unit, .. } if unit.side == s);
                events.iter().filter(hit).count()
            };
            let taken = events
                .iter()
                .filter(|e| matches!(e, Event::CityCaptured { .. }));
            json!({
                "scores": game.scores(),
                "lost": Side::ALL.map(lost),
                "captured": taken.count(),
            })
        })
        .collect();
    let report = Report::new(&playback);
    let moments = report
        .moments
        .iter()
        .map(|m| json!({ "from": m.from, "to": m.to, "text": m.text }));
    let info = json!({
        "report": {
            "headline": report.headline,
            "moments": moments.collect::<Vec<_>>(),
            "advantage": report.advantage,
            "diagnosis": Side::ALL.map(|s| Diagnosis::new(&playback, s).lines(true)),
        },
        "id": replay::id(&file),
        "map": name,
        "info": describe_map(&map),
        "seed": replay.seed.to_string(),
        "turns": turns,
        "forfeits": playback.forfeits.map(|r| r.map(reason)),
        "winner": playback.winner().map(side),
        "outcome": playback.last().outcome().map(outcome),
    });
    Ok((playback, info))
}

/// 第 `turn` 回合結束後的局面，以及那一回合發生的事。
pub fn frame(playback: &Playback, turn: usize, view: View) -> Result<Value, String> {
    let game = playback.games.get(turn).ok_or("沒有這個回合")?;
    let view = view.side();
    let events: Vec<Value> = match turn.checked_sub(1) {
        None => vec![],
        Some(before) => playback.events[before]
            .iter()
            .filter_map(|e| report(&playback.games[before], game, e, view))
            .collect(),
    };
    Ok(json!({
        "state": snapshot(game, view),
        "events": events,
        "overlays": overlays(game, view),
    }))
}

/// 疊加顯示的範圍。單方視角只用那一方看得到的單位計算。
fn overlays(game: &Game, view: Option<Side>) -> Value {
    let map = game.map();
    let shown = |s: Side| {
        game.living(s)
            .filter(move |u| view.is_none_or(|v| v == s || game.is_visible(v, u.pos)))
    };
    let near = |s: Side, range: fn(Kind) -> u32| -> Vec<Cell> {
        cells(map)
            .filter(|&h| shown(s).any(|u| u.pos != h && u.pos.distance(h) <= range(u.kind)))
            .map(cell)
            .collect()
    };
    let strength = |s: Side, h: Hex| -> u32 {
        shown(s)
            .map(|u| (power(u.kind, u.hp), u.pos.distance(h)))
            .filter(|&(_, far)| far < INFLUENCE_RANGE)
            .map(|(power, far)| power * (INFLUENCE_RANGE - far) / INFLUENCE_RANGE)
            .sum()
    };
    let control = |s: Side| -> Vec<Cell> {
        cells(map)
            .filter(|&h| strength(s, h) > strength(s.enemy(), h))
            .map(cell)
            .collect()
    };
    let sight = |s: Side| -> Vec<Cell> {
        if view.is_some_and(|v| v != s) {
            return vec![];
        }
        cells(map)
            .filter(|&h| game.is_visible(s, h))
            .map(cell)
            .collect()
    };
    json!({
        "sight": Side::ALL.map(sight),
        "threat": Side::ALL.map(|s| near(s, Kind::range)),
        "control": Side::ALL.map(control),
    })
}

fn mismatch(m: Mismatch) -> String {
    match m {
        Mismatch::Engine(v) => {
            format!("這份重播使用規則版本 {v}，網頁目前是版本 {ENGINE_VERSION}，無法重算。")
        }
        Mismatch::Map => "找不到這份重播使用的地圖。".into(),
        Mismatch::Deployment => "重播檔的部署不合規則，內容已被更動。".into(),
        Mismatch::State(turn) => {
            format!("第 {turn} 回合的雜湊不符。這份重播被更動過，或不是由正式引擎產生。")
        }
        Mismatch::Ending => "重播檔的結尾和規則不符，內容已被更動。".into(),
    }
}

fn reason(r: Reason) -> &'static str {
    match r {
        Reason::OutOfFuel => "out_of_fuel",
        Reason::Crashed => "crashed",
        Reason::StackOverflow => "stack_overflow",
        Reason::TooMuchMemory => "too_much_memory",
        Reason::BadOutput => "bad_output",
        Reason::BadDeployment => "bad_deployment",
    }
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| (b as char).to_digit(16);
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|p| Some((digit(p[0])? * 16 + digit(*p.get(1)?)?) as u8))
        .collect()
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
