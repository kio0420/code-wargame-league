use alloc::vec::Vec;

use crate::hex::Hex;
use crate::rng::Fnv;
use crate::unit::{Kind, Side};

pub const MAX_MAP_SIDE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Plain,
    Forest,
    Mountain,
    River,
    Road,
    City,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapError {
    Empty,
    TooLarge,
    /// 各列長度不同（列號從 0 開始）。
    UnevenRow(usize),
    UnknownSymbol(char),
    /// 每方必須剛好有一個總部。
    HeadquartersCount,
}

/// 總部也是城市，開局由各自的一方控制。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    width: u8,
    height: u8,
    terrain: Vec<Terrain>,
    hq: [Hex; 2],
    cities: Vec<Hex>,
}

impl Map {
    /// 解析文字地圖。空白會被忽略，因此奇數列可以縮排來對齊六角格。
    ///
    /// `.` 平原、`f` 森林、`^` 山地、`~` 河流、`=` 道路、`C` 城市、`R` 紅方總部、`B` 藍方總部。
    pub fn parse(text: &str) -> Result<Self, MapError> {
        let mut width = 0;
        let mut height = 0;
        let mut terrain = Vec::new();
        let mut hq = [None; 2];
        let mut cities = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if height == MAX_MAP_SIDE {
                return Err(MapError::TooLarge);
            }
            let mut col = 0;
            for symbol in line.chars().filter(|c| !c.is_whitespace()) {
                if col == MAX_MAP_SIDE {
                    return Err(MapError::TooLarge);
                }
                let here = Hex::from_offset(col as u8, height as u8);
                let tile = match symbol {
                    '.' => Terrain::Plain,
                    'f' => Terrain::Forest,
                    '^' => Terrain::Mountain,
                    '~' => Terrain::River,
                    '=' => Terrain::Road,
                    'C' | 'R' | 'B' => Terrain::City,
                    other => return Err(MapError::UnknownSymbol(other)),
                };
                if tile == Terrain::City {
                    cities.push(here);
                }
                if matches!(symbol, 'R' | 'B') {
                    let slot = &mut hq[usize::from(symbol == 'B')];
                    if slot.replace(here).is_some() {
                        return Err(MapError::HeadquartersCount);
                    }
                }
                terrain.push(tile);
                col += 1;
            }
            if height == 0 {
                width = col;
            } else if col != width {
                return Err(MapError::UnevenRow(height));
            }
            height += 1;
        }
        if height == 0 {
            return Err(MapError::Empty);
        }
        let [Some(red), Some(blue)] = hq else {
            return Err(MapError::HeadquartersCount);
        };
        Ok(Map {
            width: width as u8,
            height: height as u8,
            terrain,
            hq: [red, blue],
            cities,
        })
    }

    pub fn width(&self) -> u8 {
        self.width
    }

    pub fn height(&self) -> u8 {
        self.height
    }

    pub fn hq(&self, side: Side) -> Hex {
        self.hq[side.index()]
    }

    /// 所有城市（含總部），依列、欄排序。
    pub fn cities(&self) -> &[Hex] {
        &self.cities
    }

    pub fn terrain(&self, at: Hex) -> Option<Terrain> {
        self.index(at).map(|i| self.terrain[i])
    }

    /// 進入該格的成本；在地圖外或不能通行時為 `None`。
    pub fn enter_cost(&self, kind: Kind, at: Hex) -> Option<u32> {
        kind.move_cost(self.terrain(at)?)
    }

    /// 旋轉 180 度後地形相同，且雙方總部互換。排名賽地圖必須符合。
    pub fn is_symmetric(&self) -> bool {
        // 列數為奇數時，旋轉後的奇數列會往反方向偏移，不是同一張格子。
        let size = self.terrain.len();
        self.height.is_multiple_of(2)
            && (0..size / 2).all(|i| self.terrain[i] == self.terrain[size - 1 - i])
            && self.index(self.hq[0]).map(|i| size - 1 - i) == self.index(self.hq[1])
    }

    /// 識別地圖內容用，不是防竄改用的密碼學雜湊。
    pub fn hash(&self) -> u64 {
        let mut h = Fnv::new();
        h.byte(self.width);
        h.byte(self.height);
        for &t in &self.terrain {
            h.byte(t as u8);
        }
        for hq in self.hq {
            h.hex(hq);
        }
        h.finish()
    }

    pub(crate) fn size(&self) -> usize {
        self.terrain.len()
    }

    pub(crate) fn index(&self, at: Hex) -> Option<usize> {
        let row = i32::from(at.r);
        if row < 0 || row >= i32::from(self.height) {
            return None;
        }
        let col = i32::from(at.q) + row / 2;
        if col < 0 || col >= i32::from(self.width) {
            return None;
        }
        Some((row * i32::from(self.width) + col) as usize)
    }
}
