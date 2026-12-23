use game_core::{DIRECTIONS, Hex, Kind, Map};

/// 相鄰的六格，可能在地圖外。
pub fn neighbors(h: Hex) -> impl Iterator<Item = Hex> {
    DIRECTIONS.into_iter().map(move |(dq, dr)| Hex {
        q: h.q + dq,
        r: h.r + dr,
    })
}

/// 每格一個值的地圖。讀取地圖外的格子得到 `None`。
///
/// 四周多留一圈，尋路時就不必檢查邊界；圈內的值不會被 `get`、`set` 碰到。
#[derive(Clone)]
pub struct Grid<T> {
    width: usize,
    height: usize,
    cells: Vec<T>,
}

impl<T: Copy> Grid<T> {
    pub fn new(map: &Map, value: T) -> Self {
        let (width, height) = (usize::from(map.width()), usize::from(map.height()));
        Grid {
            width,
            height,
            cells: vec![value; (width + 2) * (height + 2)],
        }
    }

    fn index(&self, at: Hex) -> Option<usize> {
        let (row, col) = (at.r as usize, (at.q + (at.r >> 1)) as usize);
        // 負數轉成 usize 後會很大，一次比較就能排除。
        (row < self.height && col < self.width).then(|| (row + 1) * (self.width + 2) + col + 1)
    }

    fn hex(&self, index: usize) -> Hex {
        let (row, col) = (index / (self.width + 2) - 1, index % (self.width + 2) - 1);
        Hex::from_offset(col as u8, row as u8)
    }

    pub fn get(&self, at: Hex) -> Option<T> {
        self.index(at).map(|i| self.cells[i])
    }

    pub fn set(&mut self, at: Hex, value: T) {
        if let Some(i) = self.index(at) {
            self.cells[i] = value;
        }
    }

    /// 對距離 `center` 不超過 `radius` 的每一格執行 `f(值, 距離)`。
    pub fn within(&mut self, center: Hex, radius: u32, mut f: impl FnMut(&mut T, u32)) {
        let reach = radius as i16;
        for dr in -reach..=reach {
            for dq in (-reach).max(-dr - reach)..=reach.min(-dr + reach) {
                let at = Hex {
                    q: center.q + dq,
                    r: center.r + dr,
                };
                if let Some(i) = self.index(at) {
                    f(&mut self.cells[i], at.distance(center));
                }
            }
        }
    }

    /// 由左到右、由上到下的所有格子。
    pub fn iter(&self) -> impl Iterator<Item = (Hex, T)> {
        (0..self.height).flat_map(move |row| {
            (0..self.width).map(move |col| {
                let i = (row + 1) * (self.width + 2) + col + 1;
                (Hex::from_offset(col as u8, row as u8), self.cells[i])
            })
        })
    }
}

/// 不能進入的格子的成本。
const WALL: u8 = u8::MAX;
const FAR: u32 = u32::MAX;

/// 某兵種進入每一格的成本，整回合共用。
pub(crate) fn entry_costs(map: &Map, kind: Kind, bridge: impl Fn(Hex) -> bool) -> Grid<u8> {
    let mut grid = Grid::new(map, WALL);
    for (h, _) in Grid::new(map, ()).iter() {
        let cost = map.terrain(h).and_then(|t| kind.move_cost(t, bridge(h)));
        grid.set(h, cost.map_or(WALL, |c| c as u8));
    }
    grid
}

/// 從一格出發，到各格的最低移動成本。
pub struct Paths {
    start: usize,
    cost: Grid<u32>,
    /// 前一格。
    from: Vec<u16>,
}

impl Paths {
    /// 不進入 `closed` 中任何一張圖標為 `true` 的格子。
    pub fn search(enter: &Grid<u8>, start: Hex, limit: u32, closed: &[&Grid<bool>]) -> Self {
        let mut cost = Grid {
            width: enter.width,
            height: enter.height,
            cells: vec![FAR; enter.cells.len()],
        };
        let mut from = vec![0; enter.cells.len()];
        let start = enter.index(start).expect("起點在地圖內");
        cost.cells[start] = 0;
        let line = enter.width + 2;
        // 每步成本最多 12，所以 16 個輪流使用的桶子就足夠。
        let mut buckets: [Vec<u16>; 16] = Default::default();
        buckets[0].push(start as u16);
        let (mut spent, mut waiting) = (0u32, 1);
        while waiting > 0 {
            let mut bucket = std::mem::take(&mut buckets[spent as usize % 16]);
            waiting -= bucket.len();
            for &at in &bucket {
                let i = usize::from(at);
                if cost.cells[i] < spent {
                    continue;
                }
                // 奇數列右移半格；外圈多了一列，所以奇偶剛好相反。
                let shift = usize::from((i / line).is_multiple_of(2));
                let up = i - line - 1 + shift;
                let down = i + line - 1 + shift;
                for next in [i + 1, up + 1, up, i - 1, down, down + 1] {
                    let step = enter.cells[next];
                    if step == WALL {
                        continue;
                    }
                    let total = spent + u32::from(step);
                    if total >= cost.cells[next]
                        || total > limit
                        || closed.iter().any(|c| c.cells[next])
                    {
                        continue;
                    }
                    cost.cells[next] = total;
                    from[next] = at;
                    buckets[total as usize % 16].push(next as u16);
                    waiting += 1;
                }
            }
            // 重複使用同一塊記憶體。每步至少花 2 點，所以這個桶子目前是空的。
            bucket.clear();
            buckets[spent as usize % 16] = bucket;
            spent += 1;
        }
        Paths { start, cost, from }
    }

    pub fn cost(&self, to: Hex) -> Option<u32> {
        self.cost.get(to).filter(|&c| c != FAR)
    }

    /// 不含起點的完整路徑。到不了時是空的。
    pub fn to(&self, to: Hex) -> Vec<Hex> {
        let mut path = Vec::new();
        if self.cost(to).is_none() {
            return path;
        }
        let mut at = self.cost.index(to).unwrap_or(self.start);
        while at != self.start {
            path.push(self.cost.hex(at));
            at = self.from[at].into();
        }
        path.reverse();
        path
    }

    /// 包含起點，依位置排序。
    pub fn reached(&self) -> impl Iterator<Item = (Hex, u32)> {
        self.cost.iter().filter(|&(_, c)| c != FAR)
    }

    /// 走到 `goal`；它不能進入時，改走到旁邊最近的格子。
    pub fn approach(&self, goal: Hex) -> Option<(u32, Hex)> {
        if let Some(cost) = self.cost(goal) {
            return Some((cost, goal));
        }
        neighbors(goal)
            .filter_map(|h| self.cost(h).map(|c| (c, h)))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 和逐格放寬的簡單算法比較，並確認路徑相鄰、成本相符。
    #[test]
    fn paths_match_a_simple_search() {
        let map = Map::parse(include_str!("../../../maps/valley.txt")).unwrap();
        let bridge = |h: Hex| h == Hex::from_offset(8, 4);
        for kind in Kind::ALL {
            let enter = entry_costs(&map, kind, bridge);
            let mut closed = Grid::new(&map, false);
            closed.set(Hex::from_offset(5, 5), true);
            let start = Hex::from_offset(1, 6);
            let paths = Paths::search(&enter, start, 60, &[&closed]);

            let mut simple = Grid::new(&map, None);
            simple.set(start, Some(0));
            for _ in 0..200 {
                for (h, _) in Grid::new(&map, ()).iter() {
                    let step = kind.move_cost(map.terrain(h).unwrap(), bridge(h));
                    let near = neighbors(h).filter_map(|n| simple.get(n).flatten()).min();
                    let old = simple.get(h).flatten();
                    if let (Some(step), Some(near)) = (step, near)
                        && closed.get(h) == Some(false)
                        && near + step <= 60
                        && old.is_none_or(|c| near + step < c)
                    {
                        simple.set(h, Some(near + step));
                    }
                }
            }
            for (h, expected) in simple.iter() {
                assert_eq!(paths.cost(h), expected, "{kind:?} {h:?}");
                let (mut at, mut sum) = (start, 0);
                for next in paths.to(h) {
                    assert_eq!(at.distance(next), 1);
                    sum += u32::from(enter.get(next).unwrap());
                    at = next;
                }
                assert_eq!(sum, expected.unwrap_or(0));
            }
        }
    }
}
