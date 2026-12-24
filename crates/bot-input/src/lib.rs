//! 指揮官每次收到的輸入。沙箱與瀏覽器共用，所以相同種子在兩邊會打出相同的對戰。
use bot_abi::{Init, Turn};
use game_core::{Game, Map, Side};
use sha2::{Digest, Sha256};

/// `side` 在部署前收到的輸入。
pub fn init_input(map: &Map, seed: u64, side: Side) -> Vec<u8> {
    Init::new(map, side, commander_seed(seed, side, 0)).encode()
}

/// `side` 在下一回合收到的輸入，只含它看得到的資訊。
pub fn turn_input(game: &Game, seed: u64, side: Side) -> Vec<u8> {
    let seed = commander_seed(seed, side, game.turns_played() + 1);
    Turn::new(&game.observe(side), side, seed).encode(side)
}

/// 給指揮官的種子。無法從它反推戰鬥亂數的種子，雙方與每回合也各不相同。
fn commander_seed(seed: u64, side: Side, turn: u32) -> u64 {
    let hash = Sha256::new()
        .chain_update(b"code-wargame-league/commander-seed/1")
        .chain_update(seed.to_le_bytes())
        .chain_update([side as u8])
        .chain_update(turn.to_le_bytes())
        .finalize();
    let mut first = [0; 8];
    first.copy_from_slice(&hash[..8]);
    u64::from_le_bytes(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commander_seeds_are_distinct_and_stable() {
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..20 {
            for side in Side::ALL {
                for turn in 0..=120 {
                    assert!(seen.insert(commander_seed(seed, side, turn)));
                }
            }
        }
        assert!(
            (0..1000).all(|seed| !seen.contains(&seed)),
            "不可露出對戰種子"
        );
        // 改變推導方式會讓舊的對戰無法重現。
        assert_eq!(commander_seed(1, Side::Red, 0), 4_166_831_316_770_410_746);
    }
}
