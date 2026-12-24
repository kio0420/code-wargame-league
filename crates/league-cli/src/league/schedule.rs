//! 賽程與種子。執行比賽和驗證結果使用同一段程式，所以驗證時能知道應該有哪些場次。
use game_core::Side;
use sha2::{Digest, Sha256};

/// 40 名以下打循環賽，超過時先打瑞士制。
const ROUND_ROBIN_MAX: usize = 40;
const SWISS_ROUNDS: usize = 8;
const FINALISTS: usize = 16;
/// 每組對手在每張地圖上用幾個種子；每個種子都交換陣營各打一場。
pub const SEEDS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    /// 全部賽程中的編號，也是重播的檔名。
    pub number: usize,
    /// 紅、藍雙方在參賽名單裡的位置。
    pub sides: [usize; 2],
    pub map: usize,
    pub seed: u32,
}

/// `None` 是作廢，`Some(None)` 是平手。
pub type Winner = Option<Option<Side>>;

/// 由截止後的主分支 commit 與賽事編號決定，所以提交時無法預測。
pub struct Seeds([u8; 32]);

impl Seeds {
    pub fn new(commit: &str, event: &str) -> Self {
        Seeds(Sha256::digest(format!("code-wargame-league\n{commit}\n{event}")).into())
    }

    /// 32 位元，讓作者能在網頁練兵場與 CLI 重現同一場。
    fn of(&self, map: usize, a: &str, b: &str, n: u32) -> u32 {
        let hash = Sha256::new()
            .chain_update(self.0)
            .chain_update(format!("\n{map}\n{a}\n{b}\n{n}"))
            .finalize();
        u32::from_le_bytes([hash[0], hash[1], hash[2], hash[3]])
    }
}

/// 排出整個賽事。`play` 打完一批場次，並依順序回傳結果；瑞士制的下一輪由前面的結果決定。
pub fn tournament(
    names: &[String],
    maps: usize,
    seeds: &Seeds,
    mut play: impl FnMut(&[Match]) -> Result<Vec<Winner>, String>,
) -> Result<(), String> {
    let everyone: Vec<usize> = (0..names.len()).collect();
    let mut next = 0;
    let mut run = |pairs: &[(usize, usize)]| -> Result<Vec<(Match, Winner)>, String> {
        let mut matches = vec![];
        for &(a, b) in pairs {
            for map in 0..maps {
                for n in 0..SEEDS {
                    let seed = seeds.of(map, &names[a], &names[b], n);
                    for sides in [[a, b], [b, a]] {
                        matches.push(Match {
                            number: next,
                            sides,
                            map,
                            seed,
                        });
                        next += 1;
                    }
                }
            }
        }
        let results = play(&matches)?;
        if results.len() != matches.len() {
            return Err("結果的數量不符".into());
        }
        Ok(matches.into_iter().zip(results).collect())
    };
    if names.len() <= ROUND_ROBIN_MAX {
        return run(&all_pairs(&everyone)).map(|_| ());
    }

    // 積分以半分為單位。同分時用種子決定的順序，不偏袒先報名的人。
    let mut points = vec![0u32; names.len()];
    let order: Vec<[u8; 32]> = names
        .iter()
        .map(|n| {
            Sha256::new()
                .chain_update(seeds.0)
                .chain_update(n)
                .finalize()
        })
        .map(Into::into)
        .collect();
    let mut met = vec![vec![false; names.len()]; names.len()];
    let mut rested = vec![false; names.len()];
    let ranked = |points: &[u32]| {
        let mut all = everyone.clone();
        all.sort_by_key(|&i| (std::cmp::Reverse(points[i]), order[i]));
        all
    };
    for _ in 0..SWISS_ROUNDS {
        let mut waiting = ranked(&points);
        if waiting.len() % 2 == 1 {
            // 輪空的人得到一組平手的分數，每人最多一次。
            let at = waiting.iter().rposition(|&i| !rested[i]).unwrap_or(0);
            let resting = waiting.remove(at);
            rested[resting] = true;
            points[resting] += maps as u32 * SEEDS * 2;
        }
        let pairs = pair_up(waiting, &met);
        for &(a, b) in &pairs {
            (met[a][b], met[b][a]) = (true, true);
        }
        for (m, winner) in run(&pairs)? {
            for side in Side::ALL {
                points[m.sides[side.index()]] += match winner {
                    Some(Some(w)) if w == side => 2,
                    Some(Some(_)) => 0,
                    // 作廢視同平手，不影響下一輪的配對。
                    Some(None) | None => 1,
                };
            }
        }
    }
    // 已經交手過的組合不重複，避免種子相同的場次算兩次。
    let finalists = &ranked(&points)[..FINALISTS];
    let pairs: Vec<_> = all_pairs(finalists)
        .into_iter()
        .filter(|&(a, b)| !met[a][b])
        .collect();
    run(&pairs).map(|_| ())
}

/// 每個人找名次最接近、還沒交手的對手。`waiting` 依名次排列，人數是偶數。
fn pair_up(mut waiting: Vec<usize>, met: &[Vec<bool>]) -> Vec<(usize, usize)> {
    let mut pairs: Vec<(usize, usize)> = vec![];
    while !waiting.is_empty() {
        let a = waiting.remove(0);
        if let Some(at) = waiting.iter().position(|&b| !met[a][b]) {
            pairs.push((a, waiting.remove(at)));
            continue;
        }
        // 剩下的人都交手過了，就和名次最接近的一組交換對手。
        let b = waiting.remove(0);
        let swap = pairs.iter().enumerate().rev().find_map(|(at, &(c, d))| {
            if !met[a][c] && !met[b][d] {
                Some((at, (a, c), (b, d)))
            } else if !met[a][d] && !met[b][c] {
                Some((at, (a, d), (b, c)))
            } else {
                None
            }
        });
        match swap {
            Some((at, one, two)) => {
                pairs[at] = one;
                pairs.push(two);
            }
            None => pairs.push((a, b)),
        }
    }
    pairs
}

fn all_pairs(who: &[usize]) -> Vec<(usize, usize)> {
    let after = |i: usize| who[i + 1..].iter().map(move |&b| (who[i], b));
    (0..who.len()).flat_map(after).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// 編號小的一定獲勝。
    fn play(count: usize) -> Vec<Match> {
        let names: Vec<String> = (0..count).map(|n| format!("bot-{n}")).collect();
        let mut all: Vec<Match> = vec![];
        let stronger = |m: &Match| Some(Some(Side::ALL[usize::from(m.sides[0] > m.sides[1])]));
        tournament(&names, 2, &Seeds::new("abc", "s0"), |matches| {
            all.extend(matches);
            Ok(matches.iter().map(stronger).collect())
        })
        .unwrap();
        assert!(all.iter().enumerate().all(|(n, m)| m.number == n));
        all
    }

    #[test]
    fn small_fields_play_everyone_from_both_sides() {
        let all = play(6);
        assert_eq!(all.len(), 15 * 2 * SEEDS as usize * 2);
        for pair in all.chunks(2) {
            assert_eq!((pair[0].map, pair[0].seed), (pair[1].map, pair[1].seed));
            assert_eq!(pair[0].sides, [pair[1].sides[1], pair[1].sides[0]]);
        }
        assert_eq!(play(40).len(), 780 * 8);
        assert!(play(1).is_empty() && play(0).is_empty());
    }

    #[test]
    fn large_fields_use_swiss_rounds_and_a_final() {
        for count in [41, 42, 57, 100] {
            let all = play(count);
            assert!(all.len() < 780 * 8, "{count}");
            let mut games = BTreeMap::new();
            for m in &all {
                assert_ne!(m.sides[0], m.sides[1]);
                let pair = (m.sides[0].min(m.sides[1]), m.sides[0].max(m.sides[1]));
                *games.entry(pair).or_insert(0) += 1;
            }
            assert!(games.values().all(|&n| n == 8), "每組只打一輪");
            // 前幾名最後一定全部交手過。
            assert!(
                all_pairs(&[0, 1, 2, 3])
                    .iter()
                    .all(|p| games.contains_key(p))
            );
            let played = |i| games.keys().filter(|p| p.0 == i || p.1 == i).count();
            assert!(
                (0..count).all(|i| played(i) >= SWISS_ROUNDS - 1),
                "最多輪空一次"
            );
        }
    }

    #[test]
    fn seeds_depend_on_the_commit_and_the_event() {
        let seed = |commit, event| Seeds::new(commit, event).of(0, "a", "b", 0);
        assert_eq!(seed("x", "1"), seed("x", "1"));
        assert_ne!(seed("x", "1"), seed("y", "1"));
        assert_ne!(seed("x", "1"), seed("x", "2"));
    }
}
