use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::hex::Hex;
use crate::unit::UnitRef;

pub(crate) struct Moved {
    /// 實際走過的格子（不含起點）。
    pub walked: Vec<Hex>,
    /// 被擋下時，想進入但沒進去的格子。
    pub blocked_by: Option<Hex>,
}

/// 同時移動，規則見 RULES.md「移動如何結算」。
///
/// `positions` 是所有存活單位，`paths` 是已驗證的路徑。回傳每個下令移動的單位的結果。
pub(crate) fn resolve(
    positions: &mut BTreeMap<UnitRef, Hex>,
    paths: &BTreeMap<UnitRef, &[Hex]>,
) -> BTreeMap<UnitRef, Moved> {
    let mut occupied: BTreeMap<Hex, UnitRef> = positions.iter().map(|(&u, &p)| (p, u)).collect();
    let mut results: BTreeMap<UnitRef, Moved> = paths
        .keys()
        .map(|&u| {
            let moved = Moved {
                walked: Vec::new(),
                blocked_by: None,
            };
            (u, moved)
        })
        .collect();

    for step in 0.. {
        let wants: BTreeMap<UnitRef, Hex> = paths
            .iter()
            .filter(|(u, _)| results[u].blocked_by.is_none())
            .filter_map(|(&u, path)| path.get(step).map(|&to| (u, to)))
            .collect();
        if wants.is_empty() {
            break;
        }
        let entering = winners(positions, &occupied, &wants);
        // 先全部離開再全部進入，才不會互相覆蓋。
        for u in &entering {
            occupied.remove(&positions[u]);
        }
        for (&u, &to) in &wants {
            let result = results.get_mut(&u).expect("每個移動者都有結果");
            if entering.contains(&u) {
                occupied.insert(to, u);
                positions.insert(u, to);
                result.walked.push(to);
            } else {
                result.blocked_by = Some(to);
            }
        }
    }
    results
}

/// 這一小步能成功移動的單位。
fn winners(
    positions: &BTreeMap<UnitRef, Hex>,
    occupied: &BTreeMap<Hex, UnitRef>,
    wants: &BTreeMap<UnitRef, Hex>,
) -> BTreeSet<UnitRef> {
    // 搶格：只要有敵我爭奪就沒有人進入；只有友軍時編號最小者取得資格。
    // `wants` 依編號排序，所以每格第一個出現的就是該方編號最小者。
    let mut claims: BTreeMap<Hex, Option<UnitRef>> = BTreeMap::new();
    for (&u, &to) in wants {
        claims
            .entry(to)
            .and_modify(|c| {
                if c.is_some_and(|first| first.side != u.side) {
                    *c = None;
                }
            })
            .or_insert(Some(u));
    }
    let mut winners: BTreeSet<UnitRef> = claims.into_values().flatten().collect();

    // 敵我互換：兩者都被擋。
    winners.retain(|u| {
        occupied.get(&wants[u]).is_none_or(|other| {
            other.side == u.side || wants.get(other).is_none_or(|to| *to != positions[u])
        })
    });

    // 占用：目標格的單位沒有離開就被擋，並一路往後傳。
    loop {
        let stuck: Vec<UnitRef> = winners
            .iter()
            .filter(|u| {
                occupied
                    .get(&wants[u])
                    .is_some_and(|o| !winners.contains(o))
            })
            .copied()
            .collect();
        if stuck.is_empty() {
            return winners;
        }
        for u in stuck {
            winners.remove(&u);
        }
    }
}
