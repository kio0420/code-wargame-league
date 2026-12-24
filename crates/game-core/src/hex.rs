/// 六角格的軸向座標。地圖檔使用「奇數列右移半格」的欄列座標。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hex {
    pub q: i16,
    pub r: i16,
}

pub const DIRECTIONS: [(i16, i16); 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];

impl Hex {
    /// 由地圖上的欄、列（從 0 開始）換算。地圖邊長有上限，所以不會溢位。
    pub fn from_offset(col: u8, row: u8) -> Self {
        let (col, row) = (i16::from(col), i16::from(row));
        Hex {
            q: col - row / 2,
            r: row,
        }
    }

    /// 以 i32 計算，任何輸入（包括指揮官亂填的座標）都不會溢位。
    pub fn distance(self, other: Hex) -> u32 {
        let dq = i32::from(self.q) - i32::from(other.q);
        let dr = i32::from(self.r) - i32::from(other.r);
        (dq.unsigned_abs() + dr.unsigned_abs() + (dq + dr).unsigned_abs()) / 2
    }
}
