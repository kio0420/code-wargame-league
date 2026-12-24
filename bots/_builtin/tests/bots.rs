mod common;
use common::*;

use bot_host::{Sandbox, TURN_FUEL, play};
use builtin_bots::ALL;
use game_core::*;

fn maps() -> [Map; 2] {
    MAPS.map(|(_, text)| Map::parse(text).unwrap())
}

/// 提交的 WASM 必須和目前的原始碼行為一致。失敗時執行 `bots/_builtin/build.sh`。
#[test]
fn committed_wasm_matches_the_source() {
    let sandbox = Sandbox::new().unwrap();
    let load = |name: &str| {
        let path = format!("{}/wasm/{name}.wasm", env!("CARGO_MANIFEST_DIR"));
        sandbox.load(&std::fs::read(path).unwrap()).unwrap()
    };
    let bots = ALL.map(|(name, _)| load(name));
    for map in maps() {
        for red in 0..ALL.len() {
            let blue = (red + 1) % ALL.len();
            let record = play(&sandbox, &map, [&bots[red], &bots[blue]], 11).unwrap();
            let names = [ALL[red].0, ALL[blue].0];
            assert_eq!(record.forfeits, [None, None], "{names:?}");
            let native = fight(&map, names, 11);
            assert_eq!(record.forces, native.forces, "{names:?}");
            let hashes: Vec<u64> = record.turns.iter().map(|t| t.state_hash).collect();
            assert!(hashes == native.hashes, "{names:?} 的 WASM 與原始碼不同");
            for (side, name) in names.iter().enumerate() {
                let most = record.turns.iter().map(|t| t.fuel[side]).max().unwrap();
                println!("{name}：每回合最多 {most} fuel");
                assert!(
                    most < TURN_FUEL * 3 / 5,
                    "{name} 用了 {most} fuel，太接近上限"
                );
            }
        }
    }
}

/// 面積是正式地圖（32 × 24）2.25 倍時，運算量仍要夠用。
#[test]
fn large_maps_stay_within_fuel() {
    let (width, height) = (48, 36);
    let mut cells = vec![vec!['.'; width]; height];
    cells[17].fill('=');
    cells[18].fill('=');
    for (row, col) in [(10, 20), (3, 40), (17, 20), (5, 5), (12, 30)] {
        cells[row][col] = 'C';
        cells[height - 1 - row][width - 1 - col] = 'C';
    }
    (cells[17][6], cells[18][41]) = ('R', 'B');
    let text: Vec<String> = cells.iter().map(|r| r.iter().collect()).collect();
    let map = Map::parse(&text.join("\n")).unwrap();
    assert!(map.is_symmetric());
    let sandbox = Sandbox::new().unwrap();
    for (name, _) in ALL {
        let path = format!("{}/wasm/{name}.wasm", env!("CARGO_MANIFEST_DIR"));
        let bot = sandbox.load(&std::fs::read(path).unwrap()).unwrap();
        let record = play(&sandbox, &map, [&bot, &bot], 3).unwrap();
        assert_eq!(record.forfeits, [None, None], "{name}");
        let most = record.turns.iter().flat_map(|t| t.fuel).max().unwrap();
        println!("{name}：{most} fuel");
        assert!(most < TURN_FUEL * 9 / 10, "{name} 用了 {most} fuel");
    }
}

/// 不合法命令代表策略有錯。新兵雖然隨機，也只下合法命令。
/// 也包含不對稱的地圖，這時藍方不會轉換視角。
#[test]
fn bots_only_give_legal_orders() {
    let [valley, crossing] = maps();
    let uneven = Map::parse(&MAPS[0].1.replacen('^', ".", 1)).unwrap();
    assert!(valley.is_symmetric() && crossing.is_symmetric() && !uneven.is_symmetric());
    for map in [valley, crossing, uneven] {
        for (a, _) in ALL {
            for (b, _) in ALL {
                for seed in 0..2 {
                    assert_eq!(fight(&map, [a, b], seed).invalid, [0, 0], "{a} 對 {b}");
                }
            }
        }
    }
}

/// `a` 對 `b` 的得分率（百分比），兩張地圖、交換陣營。
fn rate(a: &str, b: &str) -> u32 {
    let (mut points, mut games) = (0, 0);
    for map in maps() {
        for seed in 0..5 {
            for (names, side) in [([a, b], Side::Red), ([b, a], Side::Blue)] {
                let won = winner(fight(&map, names, seed).game.outcome());
                points += won.map_or(1, |w| if w == side { 2 } else { 0 });
                games += 2;
            }
        }
    }
    points * 100 / games
}

/// 每支對手都要做到 SPEC 第 4 節說的用途。
#[test]
fn each_bot_serves_its_purpose() {
    for (name, _) in &ALL[1..] {
        assert!(rate(name, "recruit") >= 95, "{name} 應該穩勝新兵");
    }
    assert!(rate("turtle", "charge") >= 65, "烏龜要懲罰無腦進攻");
    assert!(rate("raider", "charge") >= 65, "斷糧要懲罰不保護後方");
    for other in ["charge", "turtle", "raider"] {
        assert!(rate("staff", other) >= 65, "參謀是正式入門門檻：{other}");
    }
}

/// 同一支程式自己對打時，兩個陣營的機會必須相同。
#[test]
fn sides_are_even() {
    let [valley, _] = maps();
    let mut wins = [0i32; 2];
    for (name, _) in ALL {
        for seed in 0..60 {
            if let Some(side) = winner(fight(&valley, [name, name], seed).game.outcome()) {
                wins[side.index()] += 1;
            }
        }
    }
    println!("紅 {}、藍 {}", wins[0], wins[1]);
    // 約三個標準差。種子固定，所以結果不會時好時壞。
    let total = f64::from(wins[0] + wins[1]);
    assert!(f64::from((wins[0] - wins[1]).abs()) < 3.0 * total.sqrt());
}
