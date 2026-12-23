use bot_abi::Turn;
use game_core::{Kind, Order, Placement};

use crate::{Info, Strategy, field::*};

/// 衝鋒：以裝甲為主，全軍直取敵方總部，擋路的就打。不留守軍，也不管城市與補給。
pub struct Charge;

const FORCE: [Kind; 8] = [
    Kind::Armor,
    Kind::Armor,
    Kind::Armor,
    Kind::Armor,
    Kind::Armor,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Recon,
];

impl Strategy for Charge {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        (Charge, deploy(info, &FORCE))
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut field = Field::new(info, turn);
        for u in front_first(turn, info.enemy_home) {
            field.begin(u);
            // 已經站上敵方總部就不離開，守住 2 回合即獲勝。
            if u.pos == info.enemy_home || !field.attack(u) {
                let paths = field.paths(u);
                field.advance(u, &paths, info.enemy_home);
            }
        }
        field.finish()
    }
}
