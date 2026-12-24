use alloc::vec::Vec;

use crate::game::Game;
use crate::hex::Hex;
use crate::unit::{Kind, Side, Unit};
use crate::works::Works;

/// 一方在回合開始時能知道的一切。地形是公開的，直接從地圖讀取。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    /// 即將下令的回合，從 1 開始。
    pub turn: u32,
    pub scores: [u32; 2],
    pub units: Vec<Unit>,
    pub enemies: Vec<EnemyView>,
    pub cities: Vec<CityView>,
    /// 己方曾看到的工事與橋樑，依位置排序。
    pub works: Vec<WorksView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnemyView {
    pub id: u16,
    pub kind: Kind,
    pub hp: u32,
    pub pos: Hex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CityView {
    pub pos: Hex,
    /// 最後一次看到時的控制者；不在視野內時可能已經過時。
    pub last_known_owner: Option<Side>,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorksView {
    pub pos: Hex,
    /// 最後一次看到時的狀態。
    pub last_known: Works,
    pub visible: bool,
}

impl Game {
    /// 視野只看距離，不受地形阻擋。
    pub fn is_visible(&self, side: Side, at: Hex) -> bool {
        self.living(side)
            .any(|u| u.pos.distance(at) <= u.kind.sight())
    }

    pub fn observe(&self, side: Side) -> Observation {
        Observation {
            turn: self.turns_played() + 1,
            scores: self.scores(),
            units: self.living(side).cloned().collect(),
            enemies: self
                .living(side.enemy())
                .filter(|u| self.is_visible(side, u.pos))
                .map(|u| EnemyView {
                    id: u.id,
                    kind: u.kind,
                    hp: u.hp,
                    pos: u.pos,
                })
                .collect(),
            cities: self
                .map()
                .cities()
                .iter()
                .zip(self.known_owners(side))
                .map(|(&pos, &last_known_owner)| CityView {
                    pos,
                    last_known_owner,
                    visible: self.is_visible(side, pos),
                })
                .collect(),
            works: self
                .known_works(side)
                .iter()
                .map(|(&pos, &last_known)| WorksView {
                    pos,
                    last_known,
                    visible: self.is_visible(side, pos),
                })
                .collect(),
        }
    }
}
