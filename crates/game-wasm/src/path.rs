use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use game_core::{DIRECTIONS, Hex, Kind, Map};

/// 從 `start` 出發到各格的最低成本與前一格。
pub struct Paths {
    start: Hex,
    reached: BTreeMap<Hex, (u32, Hex)>,
}

impl Paths {
    /// `bridge` 回答己方是否知道該格有橋；`closed` 的格子不會進入。
    pub fn search(
        map: &Map,
        kind: Kind,
        start: Hex,
        limit: u32,
        bridge: impl Fn(Hex) -> bool,
        closed: impl Fn(Hex) -> bool,
    ) -> Self {
        let mut reached = BTreeMap::from([(start, (0, start))]);
        let mut queue = BinaryHeap::from([Reverse((0, start))]);
        while let Some(Reverse((spent, at))) = queue.pop() {
            if reached[&at].0 < spent {
                continue;
            }
            for (dq, dr) in DIRECTIONS {
                let next = Hex {
                    q: at.q + dq,
                    r: at.r + dr,
                };
                let cost = map
                    .terrain(next)
                    .and_then(|t| kind.move_cost(t, bridge(next)));
                let Some(total) = cost.map(|c| c + spent).filter(|&t| t <= limit) else {
                    continue;
                };
                if closed(next) || reached.get(&next).is_some_and(|&(c, _)| c <= total) {
                    continue;
                }
                reached.insert(next, (total, at));
                queue.push(Reverse((total, next)));
            }
        }
        Paths { start, reached }
    }

    pub fn cost(&self, to: Hex) -> Option<u32> {
        self.reached.get(&to).map(|&(c, _)| c)
    }

    /// 不含起點的完整路徑。
    pub fn to(&self, to: Hex) -> Vec<Hex> {
        let mut path = Vec::new();
        let mut at = to;
        while at != self.start {
            path.push(at);
            at = self.reached[&at].1;
        }
        path.reverse();
        path
    }

    pub fn destinations(&self) -> impl Iterator<Item = Hex> {
        self.reached.keys().copied().filter(|&h| h != self.start)
    }
}
