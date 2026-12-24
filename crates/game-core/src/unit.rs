use crate::hex::Hex;
use crate::map::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Red,
    Blue,
}

impl Side {
    pub const ALL: [Side; 2] = [Side::Red, Side::Blue];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn enemy(self) -> Side {
        match self {
            Side::Red => Side::Blue,
            Side::Blue => Side::Red,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Infantry,
    Armor,
    Artillery,
    Recon,
    Engineer,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Infantry,
        Kind::Armor,
        Kind::Artillery,
        Kind::Recon,
        Kind::Engineer,
    ];

    pub fn max_hp(self) -> u32 {
        [100, 120, 70, 60, 80][self as usize]
    }

    pub fn attack(self) -> u32 {
        [24, 40, 36, 14, 14][self as usize]
    }

    pub fn defense(self) -> u32 {
        [28, 24, 10, 12, 20][self as usize]
    }

    /// 移動力，單位是「平原格數」。
    pub fn movement(self) -> u32 {
        [3, 5, 2, 7, 3][self as usize]
    }

    /// 每回合可用的移動點數：平原每格 3 點，道路每格 2 點。
    pub fn move_points(self) -> u32 {
        self.movement() * 3
    }

    pub fn sight(self) -> u32 {
        [3, 3, 2, 6, 2][self as usize]
    }

    pub fn range(self) -> u32 {
        [1, 1, 3, 1, 1][self as usize]
    }

    /// 射程超過 1 的兵種一律在第 2 步（移動前）攻擊，即使目標就在旁邊。
    pub fn is_ranged(self) -> bool {
        self.range() > 1
    }

    /// 編組花費，也是被殲滅時對方得到的分數。
    pub fn cost(self) -> u32 {
        [110, 160, 200, 60, 80][self as usize]
    }

    /// 進入地形所需的移動點數；`None` 表示不能通行。河流要有橋才能通行。
    pub fn move_cost(self, terrain: Terrain, bridge: bool) -> Option<u32> {
        let foot = matches!(self, Kind::Infantry | Kind::Engineer);
        Some(match terrain {
            Terrain::Plain | Terrain::City => 3,
            Terrain::Road => 2,
            Terrain::Forest => {
                if foot {
                    4
                } else {
                    6
                }
            }
            Terrain::Mountain => match self {
                Kind::Infantry | Kind::Engineer | Kind::Artillery => 6,
                Kind::Recon => 9,
                Kind::Armor => 12,
            },
            Terrain::River => return bridge.then_some(3),
        })
    }

    /// 防守時的地形加成，單位是百分比。
    pub fn terrain_guard(self, terrain: Terrain) -> u32 {
        match (self, terrain) {
            (Kind::Infantry, Terrain::Forest) => 140,
            (Kind::Infantry, Terrain::Mountain | Terrain::City) => 160,
            (Kind::Armor, Terrain::Plain | Terrain::Road) => 115,
            (Kind::Armor, Terrain::Forest | Terrain::Mountain) => 100,
            (_, Terrain::Forest) => 115,
            (_, Terrain::Mountain) => 130,
            (_, Terrain::City) => 120,
            // 只有站在橋上時才會在河流格防守。
            (_, Terrain::River) => 80,
            _ => 100,
        }
    }
}

/// 全場唯一的單位代號。`id` 是該方的部署順序。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnitRef {
    pub side: Side,
    pub id: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub kind: Kind,
    pub pos: Hex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub id: u16,
    pub kind: Kind,
    /// 陣亡單位保留在名單中，生命為 0。
    pub hp: u32,
    pub pos: Hex,
    /// 上一回合的移動是否被擋下。
    pub blocked: bool,
    /// 連續沒有補給的回合數。
    pub cut_turns: u32,
}

impl Unit {
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }
}
