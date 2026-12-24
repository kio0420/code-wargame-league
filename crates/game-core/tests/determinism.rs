//! 可重現性：同種子、不同平台、不同命令順序都必須得到相同結果。
mod common;
use common::*;
use game_core::*;

fn battle(seed: u64, shuffle: bool) -> Vec<u64> {
    simulate(seed, shuffle).0
}

fn events(seed: u64) -> Vec<Event> {
    simulate(seed, false).1
}

fn simulate(seed: u64, shuffle: bool) -> (Vec<u64>, Vec<Event>) {
    // 有河流的小地圖，讓補給、架橋與戰鬥都會發生。
    let map = Map::parse(
        ". . f ~ . . . .
         . R = ~ . . f .
         . . . ~ C . . .
         . . . C ~ . . .
         . f . . ~ = B .
         . . . . ~ f . .",
    )
    .unwrap();
    assert!(map.is_symmetric());
    use Kind::*;
    let kinds = [Infantry, Armor, Artillery, Recon, Engineer, Infantry];
    let deploy = |side: Side| -> Vec<Placement> {
        let hq = map.hq(side);
        let zone = (0..map.height())
            .flat_map(|r| (0..map.width()).map(move |c| at(c, r)))
            .filter(|&h| h.distance(hq) <= 1);
        kinds.iter().zip(zone).map(|(&k, p)| unit(k, p)).collect()
    };
    let (red, blue) = (deploy(Side::Red), deploy(Side::Blue));
    let mut game = Game::new(map, [&red, &blue], seed).unwrap();
    let mut rng = Rng(seed ^ 99);
    let mut hashes = vec![game.state_hash()];
    let mut events = vec![];
    while game.outcome().is_none() {
        let mut orders = Side::ALL.map(|s| random_orders(&game, s, &mut rng));
        if shuffle {
            for o in &mut orders {
                o.reverse();
            }
        }
        events.extend(game.step([&orders[0], &orders[1]]).unwrap());
        hashes.push(game.state_hash());
    }
    (hashes, events)
}

#[test]
fn same_seed_gives_the_same_battle_100_times() {
    let first = battle(2026, false);
    assert!((0..100).all(|_| battle(2026, false) == first));
    assert_ne!(battle(2027, false), first);
}

#[test]
fn order_of_commands_does_not_matter() {
    for seed in 0..200 {
        assert_eq!(battle(seed, false), battle(seed, true));
    }
}

/// 確認上面的隨機對戰真的涵蓋到 T03 的規則，否則雜湊比對沒有意義。
#[test]
fn random_battles_exercise_every_rule() {
    let mut seen = [false; 6];
    for seed in 0..20 {
        for e in events(seed) {
            match e {
                Event::Fortified { .. } => seen[0] = true,
                Event::BridgeBuilt { .. } => seen[1] = true,
                Event::SupplyLost { .. } => seen[2] = true,
                Event::SupplyRestored { .. } => seen[3] = true,
                Event::Starved { .. } => seen[4] = true,
                Event::Destroyed { .. } => seen[5] = true,
                _ => {}
            }
        }
    }
    assert_eq!(seen, [true; 6]);
}

/// CI 在 Linux 與 Windows 上執行，所有回合的雜湊合併後必須等於這裡的紀錄。
/// 規則改變時才能更新，並同時提升 ENGINE_VERSION。
#[test]
fn golden_hash_is_stable_across_platforms() {
    let combined = (0..20)
        .flat_map(|seed| battle(seed, false))
        .fold(0u64, |acc, h| acc.rotate_left(5) ^ h);
    assert_eq!(combined, 0xFDD1_2FD2_20E2_19BE, "0x{combined:016X}");
}
