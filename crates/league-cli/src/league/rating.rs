//! Bradley–Terry 模型：假設甲贏乙的機率是 1 / (1 + e^(乙 − 甲))，找出最符合戰績的實力。
//!
//! 平手算雙方各半場。另外假設實力大致呈常態分布，全勝或全敗的人才不會變成無限大。

/// 實力的事前標準差，約 350 分。
const PRIOR: f64 = 2.0;
/// 換算成常見的 Elo 尺度：差 400 分時勝率約 91%。
const SCALE: f64 = 400.0 / std::f64::consts::LN_10;
const CENTER: f64 = 1500.0;
/// 95% 範圍。
const Z: f64 = 1.96;

#[derive(Clone, Copy, Debug)]
pub struct Rating {
    pub player: usize,
    pub rating: i32,
    /// 95% 範圍的一半。
    pub error: i32,
    /// 是否明顯強於下一名（95% 信心）。
    pub clear: bool,
}

/// `games[a][b]` 是 a 對 b 的得分，平手算 0.5。由強到弱排列。
pub fn rate(games: &[Vec<f64>]) -> Vec<Rating> {
    let n = games.len();
    let mut skill = vec![0.0f64; n];
    let mut covariance = vec![];
    // 函數是凸的，牛頓法幾步就會收斂；限制步長避免一開始跳太遠。
    for _ in 0..100 {
        let mut gradient: Vec<f64> = skill.iter().map(|s| -s / (PRIOR * PRIOR)).collect();
        let mut hessian = vec![vec![0.0; n]; n];
        for a in 0..n {
            hessian[a][a] += 1.0 / (PRIOR * PRIOR);
            for b in 0..n {
                let total = games[a][b] + games[b][a];
                if a == b || total == 0.0 {
                    continue;
                }
                let p = 1.0 / (1.0 + (skill[b] - skill[a]).exp());
                gradient[a] += games[a][b] - total * p;
                hessian[a][a] += total * p * (1.0 - p);
                hessian[a][b] -= total * p * (1.0 - p);
            }
        }
        covariance = inverse(hessian);
        let step: Vec<f64> = covariance
            .iter()
            .map(|row| row.iter().zip(&gradient).map(|(c, g)| c * g).sum())
            .collect();
        let largest = step.iter().fold(0.0f64, |m, s: &f64| m.max(s.abs()));
        let shrink = (1.0 / largest.max(1.0)).min(1.0);
        skill
            .iter_mut()
            .zip(&step)
            .for_each(|(s, d)| *s += d * shrink);
        if largest < 1e-9 {
            break;
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| skill[b].total_cmp(&skill[a]).then(a.cmp(&b)));
    let clear = |a: usize, b: usize| {
        let variance = covariance[a][a] + covariance[b][b] - 2.0 * covariance[a][b];
        skill[a] - skill[b] > Z * variance.max(0.0).sqrt()
    };
    order
        .iter()
        .enumerate()
        .map(|(rank, &player)| Rating {
            player,
            rating: (CENTER + SCALE * skill[player]).round() as i32,
            error: (Z * SCALE * covariance[player][player].max(0.0).sqrt()).round() as i32,
            clear: order.get(rank + 1).is_some_and(|&next| clear(player, next)),
        })
        .collect()
}

/// 對稱正定矩陣的反矩陣（高斯–喬登消去法，不需要換列）。
fn inverse(mut m: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = m.len();
    let mut inv: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect())
        .collect();
    for i in 0..n {
        let pivot = m[i][i];
        for j in 0..n {
            m[i][j] /= pivot;
            inv[i][j] /= pivot;
        }
        let (row, inv_row) = (m[i].clone(), inv[i].clone());
        for k in (0..n).filter(|&k| k != i) {
            let factor = m[k][i];
            for j in 0..n {
                m[k][j] -= factor * row[j];
                inv[k][j] -= factor * inv_row[j];
            }
        }
    }
    inv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(all: &[Rating], player: usize) -> Rating {
        *all.iter().find(|r| r.player == player).unwrap()
    }

    #[test]
    fn known_strengths_are_recovered() {
        // 照模型的期望勝率產生 1 萬場，應該得到原本的差距。
        let skill = [1.0f64, 0.0, -0.5];
        let games: Vec<Vec<f64>> = (0..3)
            .map(|a| {
                (0..3)
                    .map(|b| match a == b {
                        true => 0.0,
                        false => 10_000.0 / (1.0 + (skill[b] - skill[a]).exp()),
                    })
                    .collect()
            })
            .collect();
        let all = rate(&games);
        assert_eq!(all.iter().map(|r| r.player).collect::<Vec<_>>(), [0, 1, 2]);
        assert!((all[0].rating - all[1].rating - 174).abs() <= 1, "{all:?}");
        assert!((all[1].rating - all[2].rating - 87).abs() <= 1, "{all:?}");
        assert!(all[0].clear && all[1].clear && !all[2].clear);
    }

    #[test]
    fn extreme_records_stay_finite_and_uncertain() {
        // 0 全勝、1 與 2 平手、3 沒有出賽。
        let mut games = vec![vec![0.0; 4]; 4];
        (games[0][1], games[0][2]) = (8.0, 8.0);
        (games[1][2], games[2][1]) = (4.0, 4.0);
        let all = rate(&games);
        assert_eq!(all[0].player, 0);
        assert!((1700..3000).contains(&all[0].rating), "{all:?}");
        let [one, two, idle] = [1, 2, 3].map(|p| find(&all, p));
        assert_eq!(one.rating, two.rating);
        assert_eq!(idle.rating, 1500);
        assert!(idle.error > one.error);
        assert!(rate(&[]).is_empty());
    }
}
