use game_core::{ENGINE_VERSION, Event, Game, Map, Order, Outcome, Placement, Side};

use crate::format::{Reason, Replay, is_check, tidy};

/// 重算後的整場。`games[n]` 是第 n 回合結束後的局面，`games[0]` 是開局。
pub struct Playback {
    pub games: Vec<Game>,
    /// `events[n]` 是第 n + 1 回合發生的事。
    pub events: Vec<Vec<Event>>,
    pub forfeits: [Option<Reason>; 2],
}

/// 重播不能用這個版本的引擎與地圖重現。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mismatch {
    Engine(u32),
    Map,
    Deployment,
    /// 重算到這一回合時，狀態雜湊和紀錄不同。
    State(u32),
    /// 該結束時沒有結束，或結束後還有命令。
    Ending,
}

impl Replay {
    /// 由完整的對戰命令建立重播，並精簡命令。
    ///
    /// 對戰必須已經結束，或因為 `forfeits` 中止。
    pub fn record(
        map: &Map,
        seed: u64,
        forces: [&[Placement]; 2],
        turns: &[[Vec<Order>; 2]],
        forfeits: [Option<Reason>; 2],
    ) -> Result<Self, Mismatch> {
        let turns = turns
            .iter()
            .map(|t| [0, 1].map(|i| tidy(&t[i], forces[i].len())))
            .collect();
        let mut replay = Replay {
            engine_version: ENGINE_VERSION,
            map_hash: map.hash(),
            seed,
            forfeits,
            forces: forces.map(<[_]>::to_vec),
            turns,
            checks: vec![],
        };
        let last = replay.turns.len() as u32;
        let playback = replay.simulate(map)?;
        replay.checks = (0..)
            .zip(&playback.games)
            .filter(|(n, _)| is_check(*n, last))
            .map(|(_, game)| game.state_hash())
            .collect();
        Ok(replay)
    }

    /// 重算整場，並核對所有記錄的雜湊。
    pub fn verify(&self, map: &Map) -> Result<Playback, Mismatch> {
        if self.engine_version != ENGINE_VERSION {
            return Err(Mismatch::Engine(self.engine_version));
        }
        if self.map_hash != map.hash() {
            return Err(Mismatch::Map);
        }
        let playback = self.simulate(map)?;
        let last = self.turns.len() as u32;
        let checked = (0..)
            .zip(&playback.games)
            .filter(|(n, _)| is_check(*n, last));
        for ((n, game), &hash) in checked.zip(&self.checks) {
            if game.state_hash() != hash {
                return Err(Mismatch::State(n));
            }
        }
        Ok(playback)
    }

    fn simulate(&self, map: &Map) -> Result<Playback, Mismatch> {
        let [red, blue] = &self.forces;
        Playback::run(map, self.seed, [red, blue], &self.turns, self.forfeits)
    }
}

impl Playback {
    /// 由命令重算整場，保留每回合的局面與事件。
    pub fn run(
        map: &Map,
        seed: u64,
        forces: [&[Placement]; 2],
        turns: &[[Vec<Order>; 2]],
        forfeits: [Option<Reason>; 2],
    ) -> Result<Playback, Mismatch> {
        let game = Game::new(map.clone(), forces, seed).map_err(|_| Mismatch::Deployment)?;
        let mut games = vec![game];
        let mut events = vec![];
        for [red, blue] in turns {
            let mut game = games[games.len() - 1].clone();
            events.push(game.step([red, blue]).map_err(|_| Mismatch::Ending)?);
            games.push(game);
        }
        // 不是正常打完，就是有人失敗。
        let finished = games[games.len() - 1].outcome().is_some();
        let forfeited = forfeits.iter().any(Option::is_some);
        if finished == forfeited {
            return Err(Mismatch::Ending);
        }
        Ok(Playback {
            games,
            events,
            forfeits,
        })
    }

    pub fn last(&self) -> &Game {
        &self.games[self.games.len() - 1]
    }

    pub fn winner(&self) -> Option<Side> {
        match (self.forfeits, self.last().outcome()) {
            ([None, Some(_)], _) => Some(Side::Red),
            ([Some(_), None], _) => Some(Side::Blue),
            (_, Some(Outcome::Headquarters(side) | Outcome::Score(side))) => Some(side),
            _ => None,
        }
    }
}
