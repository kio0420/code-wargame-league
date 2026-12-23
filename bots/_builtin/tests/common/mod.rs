//! 不經沙箱、直接以原生程式對戰。輸入輸出與沙箱版完全相同，但快很多。
#![allow(dead_code)]
use bot_abi::{decode_force, decode_orders};
use bot_host::{init_input, turn_input};
use game_core::*;

pub const MAPS: [(&str, &str); 2] = [
    ("河谷", include_str!("../../../../maps/valley.txt")),
    ("渡口", include_str!("../../../../maps/crossing.txt")),
];

pub struct Fight {
    pub game: Game,
    pub forces: [Vec<Placement>; 2],
    pub hashes: Vec<u64>,
    pub invalid: [usize; 2],
}

pub fn fight(map: &Map, names: [&str; 2], seed: u64) -> Fight {
    let mut bots = names.map(|n| builtin_bots::native(n).unwrap());
    let forces = Side::ALL.map(|s| {
        let output = bots[s.index()].init(&init_input(map, seed, s));
        decode_force(&output).unwrap()
    });
    let game = Game::new(map.clone(), [&forces[0], &forces[1]], seed).unwrap();
    let mut fight = Fight {
        game,
        forces,
        hashes: vec![],
        invalid: [0; 2],
    };
    while fight.game.outcome().is_none() {
        let orders = Side::ALL.map(|s| {
            let output = bots[s.index()].turn(&turn_input(&fight.game, seed, s));
            decode_orders(&output).unwrap()
        });
        for event in fight.game.step([&orders[0], &orders[1]]).unwrap() {
            if let Event::InvalidOrder { unit, .. } = event {
                fight.invalid[unit.side.index()] += 1;
            }
        }
        fight.hashes.push(fight.game.state_hash());
    }
    fight
}

pub fn winner(outcome: Option<Outcome>) -> Option<Side> {
    match outcome {
        Some(Outcome::Headquarters(s) | Outcome::Score(s)) => Some(s),
        _ => None,
    }
}
