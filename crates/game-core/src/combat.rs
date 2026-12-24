use crate::map::Terrain;
use crate::rng::keyed;
use crate::unit::{Kind, UnitRef};
use crate::works::{WEAKENED_ATTACK, fort_guard};

/// 傷害亂數的範圍，單位是千分比。
pub const ROLL_MIN: u32 = 900;
pub const ROLL_MAX: u32 = 1100;

/// 攻擊方的狀態。
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    pub kind: Kind,
    pub hp: u32,
    /// 因斷補給而攻擊下降。
    pub weakened: bool,
}

/// 防守方的狀態。
#[derive(Clone, Copy, Debug)]
pub struct Cover {
    pub kind: Kind,
    pub terrain: Terrain,
    pub fort: u8,
}

/// SPEC 2.6 的公式。整條式子先通分，只在最後捨去一次小數。
pub fn damage(strike: Strike, cover: Cover, roll_permille: u32) -> u32 {
    let attack_percent = if strike.weakened {
        WEAKENED_ATTACK
    } else {
        100
    };
    let numerator = u64::from(strike.kind.attack())
        * u64::from(strike.hp)
        * u64::from(attack_percent)
        * 60
        * 100
        * 100
        * u64::from(roll_permille);
    let guard = u64::from(cover.kind.defense())
        * u64::from(cover.kind.terrain_guard(cover.terrain))
        * u64::from(fort_guard(cover.fort))
        + 30 * 100 * 100;
    let denominator = u64::from(strike.kind.max_hp()) * guard * 100 * 1000;
    ((numerator / denominator) as u32).max(1)
}

/// 每次攻擊的亂數只取決於種子、回合與攻擊者（每單位每回合最多攻擊一次）。
pub(crate) fn roll(seed: u64, turn: u32, attacker: UnitRef) -> u32 {
    let keys = [
        u64::from(turn),
        attacker.side.index() as u64,
        u64::from(attacker.id),
    ];
    ROLL_MIN + keyed(seed, keys, u64::from(ROLL_MAX - ROLL_MIN + 1)) as u32
}
