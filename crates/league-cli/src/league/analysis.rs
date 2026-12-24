//! 由重播重算出每場的結果、風格統計與趣味獎項。
use game_core::{Kind, Outcome, Side};
use replay::{Diagnosis, Playback, advantage};
use serde::{Deserialize, Serialize};

use super::schedule::Match;

/// 優勢至少這麼大才算領先，和戰報的關鍵時刻相同。
const LEAD: i32 = 100;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Played {
    pub number: usize,
    /// 紅、藍雙方在參賽名單裡的位置。
    pub sides: [usize; 2],
    pub map: String,
    pub seed: u32,
    /// 0 紅方、1 藍方、`null` 平手。
    pub winner: Option<usize>,
    pub headquarters: bool,
    pub scores: [u32; 2],
    pub turns: u32,
    pub forfeits: [Option<String>; 2],
    pub replay: String,
    pub lost: [u32; 2],
    pub starved: [u32; 2],
    /// 部署的兵種數量，依 `Kind::ALL` 排列。
    pub kinds: [[u32; 5]; 2],
    /// 勝方曾經落後多少優勢。
    pub comeback: i32,
    /// 領先換手幾次。
    pub swings: u32,
}

impl Played {
    pub fn new(m: &Match, map: &str, replay: String, p: &Playback) -> Self {
        let last = p.last();
        let curve: Vec<i32> = p.games.iter().map(advantage).collect();
        let winner = p.winner();
        let behind = |s: Side| {
            let sign = if s == Side::Red { -1 } else { 1 };
            curve.iter().map(|a| a * sign).max().unwrap_or(0).max(0)
        };
        let leaders: Vec<i32> = curve
            .iter()
            .filter(|a| a.abs() >= LEAD)
            .map(|a| a.signum())
            .collect();
        let diagnosis = Side::ALL.map(|s| Diagnosis::new(p, s));
        let units = |s: Side, k: Kind| p.games[0].units(s).iter().filter(|u| u.kind == k).count();
        Played {
            number: m.number,
            sides: m.sides,
            map: map.into(),
            seed: m.seed,
            winner: winner.map(Side::index),
            headquarters: matches!(last.outcome(), Some(Outcome::Headquarters(_))),
            scores: last.scores(),
            turns: last.turns_played(),
            forfeits: p.forfeits.map(|r| r.map(|r| r.key().into())),
            replay,
            lost: diagnosis
                .each_ref()
                .map(|d| d.by_kind.iter().sum::<u32>() + d.starved),
            starved: diagnosis.each_ref().map(|d| d.starved),
            kinds: Side::ALL.map(|s| Kind::ALL.map(|k| units(s, k) as u32)),
            comeback: winner.map_or(0, behind),
            swings: leaders.windows(2).filter(|w| w[0] != w[1]).count() as u32,
        }
    }

    pub fn winner(&self) -> Option<Side> {
        self.winner.map(|i| Side::ALL[i])
    }

    fn forfeited(&self) -> bool {
        self.forfeits.iter().any(Option::is_some)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Award {
    pub title: String,
    /// 得獎者在參賽名單裡的位置。
    pub player: usize,
    pub text: String,
    /// 代表場次的編號。
    pub game: Option<usize>,
}

/// 領先換手最多的一場；一樣多時看誰逆轉得最多。
pub fn best(games: &[Played]) -> Option<usize> {
    let key = |g: &&Played| (g.swings, g.comeback, std::cmp::Reverse(g.number));
    let games = games.iter().filter(|g| !g.forfeited());
    games.max_by_key(key).map(|g| g.number)
}

/// `ranking` 由強到弱。有真人參賽時優先頒給真人，內建對手只在沒有人符合時遞補。
pub fn awards(games: &[Played], ranking: &[usize], builtin: impl Fn(usize) -> bool) -> Vec<Award> {
    let mut awards = vec![];
    // 每場的每一方都是候選人，分數最高者得獎。
    let mut give = |title: &str,
                    score: &dyn Fn(&Played, usize) -> Option<i64>,
                    text: &dyn Fn(i64) -> String| {
        let candidates = games.iter().filter(|g| !g.forfeited()).flat_map(|g| {
            [0, 1]
                .into_iter()
                .filter_map(move |s| Some((score(g, s)?, g, g.sides[s])))
        });
        let best = candidates
            .max_by_key(|(n, g, player)| (!builtin(*player), *n, std::cmp::Reverse(g.number)));
        if let Some((n, g, player)) = best {
            awards.push(Award {
                title: title.into(),
                player,
                text: text(n),
                game: Some(g.number),
            });
        }
    };
    let won = |g: &Played, s: usize| g.winner == Some(s);
    give(
        "以寡擊眾獎",
        &|g, s| (won(g, s) && g.comeback >= LEAD).then_some(g.comeback.into()),
        &|n| format!("優勢落後 {n} 仍然逆轉獲勝"),
    );
    give(
        "閃電戰獎",
        &|g, s| (won(g, s) && g.headquarters).then_some(-i64::from(g.turns)),
        &|n| format!("第 {} 回合就占領總部", -n),
    );
    give(
        "鐵壁獎",
        &|g, s| (won(g, s) && !g.headquarters).then_some(-i64::from(g.lost[s])),
        &|n| format!("只損失 {} 個單位，守到最後獲勝", -n),
    );
    give(
        "自毀獎",
        &|g, s| (g.starved[s] > 0).then_some(g.starved[s].into()),
        &|n| format!("單場有 {n} 個單位因斷補給而消失"),
    );

    // 剋星：排名在後半，對第一名的得分率卻過半，取最高的。
    let Some(&first) = ranking.first() else {
        return awards;
    };
    let nemesis = ranking
        .iter()
        .skip(ranking.len().div_ceil(2))
        .filter_map(|&player| {
            let met = |g: &&Played| g.sides.contains(&player) && g.sides.contains(&first);
            let met: Vec<&Played> = games.iter().filter(met).collect();
            let half_points: usize = met
                .iter()
                .map(|g| {
                    g.winner
                        .map_or(1, |w| usize::from(g.sides[w] == player) * 2)
                })
                .sum();
            // 以百分比表示。
            let rate = (half_points * 50).checked_div(met.len())?;
            (rate > 50).then_some((!builtin(player), rate, player))
        });
    if let Some((_, rate, player)) = nemesis.max_by_key(|n| (n.0, n.1)) {
        awards.push(Award {
            title: "剋星".into(),
            player,
            text: format!("對第一名的得分率 {rate}%"),
            game: None,
        });
    }
    awards
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(number: usize, sides: [usize; 2], winner: Option<usize>) -> Played {
        Played {
            number,
            sides,
            map: "valley".into(),
            seed: 1,
            winner,
            headquarters: false,
            scores: [0, 0],
            turns: 120,
            forfeits: [None, None],
            replay: String::new(),
            lost: [5, 5],
            starved: [0, 0],
            kinds: [[0; 5]; 2],
            comeback: 0,
            swings: 0,
        }
    }

    #[test]
    fn awards_go_to_the_right_side() {
        let mut games: Vec<Played> = vec![
            game(0, [0, 1], Some(0)),
            game(1, [1, 0], Some(1)),
            game(2, [0, 3], Some(1)),
            game(3, [3, 0], Some(0)),
            game(4, [1, 2], None),
        ];
        games[0].comeback = 300;
        (games[1].headquarters, games[1].turns) = (true, 20);
        games[2].lost = [9, 1];
        games[4].starved = [0, 4];
        games[4].swings = 3;
        // 失敗的場次不能拿獎。
        games[3].forfeits[1] = Some("crashed".into());
        games[3].lost = [0, 0];

        let found = awards(&games, &[0, 1, 2, 3], |_| false);
        let list: Vec<_> = found
            .iter()
            .map(|a| (&*a.title, a.player, a.game))
            .collect();
        assert_eq!(
            list,
            [
                ("以寡擊眾獎", 0, Some(0)),
                ("閃電戰獎", 0, Some(1)),
                ("鐵壁獎", 3, Some(2)),
                ("自毀獎", 2, Some(4)),
                ("剋星", 3, None),
            ]
        );
        assert!(found[4].text.contains("100%"));
        assert_eq!(best(&games), Some(4));
        // 真人優先於內建對手。
        let found = awards(&games, &[0, 1, 2, 3], |p| p == 3);
        assert_eq!((&*found[2].title, found[2].player), ("鐵壁獎", 0));
        assert!(awards(&[], &[], |_| false).is_empty() && best(&[]).is_none());
    }
}
