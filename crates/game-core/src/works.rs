use alloc::vec::Vec;

use crate::game::Game;
use crate::hex::{DIRECTIONS, Hex};
use crate::map::{Map, Terrain};
use crate::unit::{Kind, Side};

/// 一般單位能築到的工事等級；工兵可到 `ENGINEER_FORT_LEVEL`。
pub const FORT_LEVEL: u8 = 1;
pub const ENGINEER_FORT_LEVEL: u8 = 2;
/// 從補給來源算起，補給線的總成本上限。
pub const SUPPLY_RANGE: u32 = 20;
/// 斷補給達到這個回合數後，攻擊降為 `WEAKENED_ATTACK` %。
pub const WEAKENED_AFTER: u32 = 2;
pub const WEAKENED_ATTACK: u32 = 70;
/// 斷補給達到這個回合數後，每回合損失最大生命的 `STARVE_PERCENT` %。
pub const STARVE_AFTER: u32 = 4;
pub const STARVE_PERCENT: u32 = 15;

/// 一格上的人工建設。蓋好後不會消失，雙方都能使用。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Works {
    pub fort: u8,
    pub bridge: bool,
}

impl Kind {
    pub fn max_fort(self) -> u8 {
        match self {
            Kind::Engineer => ENGINEER_FORT_LEVEL,
            _ => FORT_LEVEL,
        }
    }
}

/// 工事的防禦加成，單位是百分比。
pub fn fort_guard(level: u8) -> u32 {
    100 + 25 * u32::from(level)
}

/// 補給線進入一格的成本；`None` 表示不能通過。
pub fn supply_cost(terrain: Terrain, bridge: bool) -> Option<u32> {
    match terrain {
        Terrain::Road => Some(1),
        Terrain::Plain | Terrain::City => Some(2),
        Terrain::Forest => Some(3),
        Terrain::Mountain => Some(4),
        Terrain::River => bridge.then_some(2),
    }
}

impl Game {
    /// 目前能得到補給的所有格子。來源是己方控制的城市（含總部）；
    /// 補給線不能經過敵軍所在的格子。
    pub fn supply_area(&self, side: Side) -> Vec<Hex> {
        supply_area(
            self.map(),
            self.map()
                .cities()
                .iter()
                .copied()
                .filter(|&c| self.city_owner(c) == Some(side)),
            self.living(side.enemy()).map(|u| u.pos),
            |at| self.works(at).bridge,
        )
    }
}

/// 由補給來源、敵軍位置與橋樑計算補給範圍。
/// 指揮官與介面可以用自己看得到的資訊呼叫，得到不含迷霧情報的估計。
pub fn supply_area(
    map: &Map,
    sources: impl Iterator<Item = Hex>,
    enemies: impl Iterator<Item = Hex>,
    bridge: impl Fn(Hex) -> bool,
) -> Vec<Hex> {
    // 每格目前已知的最低成本；敵軍所在的格子設為 0，永遠不會被改善。
    let mut best = alloc::vec![SUPPLY_RANGE + 1; map.size()];
    for i in enemies.filter_map(|at| map.index(at)) {
        best[i] = 0;
    }
    // 成本很小，每個成本一個桶子就是最短路徑。
    let mut buckets = alloc::vec![Vec::new(); SUPPLY_RANGE as usize + 1];
    for source in sources {
        let Some(i) = map.index(source) else { continue };
        if best[i] > 0 {
            best[i] = 0;
            buckets[0].push((source, i));
        }
    }
    let mut area = Vec::new();
    for spent in 0..=SUPPLY_RANGE {
        for (at, i) in core::mem::take(&mut buckets[spent as usize]) {
            if best[i] < spent {
                continue; // 後來找到更短的路，已經處理過。
            }
            area.push(at);
            for (dq, dr) in DIRECTIONS {
                let next = Hex {
                    q: at.q + dq,
                    r: at.r + dr,
                };
                let Some(j) = map.index(next) else { continue };
                if best[j] <= spent {
                    continue;
                }
                let terrain = map.terrain_at(j);
                let bridged = terrain == Terrain::River && bridge(next);
                if let Some(cost) = supply_cost(terrain, bridged)
                    && spent + cost < best[j]
                {
                    best[j] = spent + cost;
                    buckets[best[j] as usize].push((next, j));
                }
            }
        }
    }
    area
}
