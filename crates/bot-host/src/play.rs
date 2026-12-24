use bot_abi::{decode_force, decode_orders};
use bot_input::{init_input, turn_input};
use game_core::{DEPLOY_RADIUS, Event, Game, Map, Order, Outcome, Placement, Side};

use crate::{CallError, Commander, Failure, INIT_FUEL, Infra, Instance, Sandbox, TURN_FUEL};

/// 指揮官失敗的時間與原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forfeit {
    /// 0 代表部署階段。
    pub turn: u32,
    pub failure: Failure,
}

#[derive(Clone, Debug)]
pub struct TurnRecord {
    pub orders: [Vec<Order>; 2],
    pub events: Vec<Event>,
    /// 結算後的狀態雜湊。
    pub state_hash: u64,
    pub fuel: [u64; 2],
}

/// 一場的完整紀錄。陣列依紅、藍排列。
#[derive(Clone, Debug)]
pub struct MatchRecord {
    pub seed: u64,
    pub winner: Option<Side>,
    /// 正常打完的結果。有任何一方失敗時是 `None`。
    pub outcome: Option<Outcome>,
    pub scores: [u32; 2],
    /// 失敗的一方。雙方在同一回合失敗時兩者都有，結果是平手。
    pub forfeits: [Option<Forfeit>; 2],
    /// 部署失敗時是空的。
    pub forces: [Vec<Placement>; 2],
    pub init_fuel: [u64; 2],
    pub turns: Vec<TurnRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayError {
    /// 雙方部署區重疊，不能用於程式對戰。
    BadMap,
    /// 該場作廢，必須重跑。
    Infra(Infra),
}

/// 讓兩個指揮官打完一場。相同的輸入必定得到相同的紀錄。
pub fn play(
    sandbox: &Sandbox,
    map: &Map,
    commanders: [&Commander; 2],
    seed: u64,
) -> Result<MatchRecord, PlayError> {
    let [red_hq, blue_hq] = Side::ALL.map(|s| map.hq(s));
    if red_hq.distance(blue_hq) <= 2 * DEPLOY_RADIUS {
        return Err(PlayError::BadMap);
    }

    let mut record = MatchRecord {
        seed,
        winner: None,
        outcome: None,
        scores: [0; 2],
        forfeits: [None, None],
        forces: [vec![], vec![]],
        init_fuel: [0; 2],
        turns: vec![],
    };

    let deployed = both(|side| {
        let mut instance = sandbox.start(commanders[side.index()])?;
        let output = instance.init(&init_input(map, seed, side))?;
        let force = decode_force(&output).map_err(Failure::BadOutput)?;
        // 單獨檢查每一方，才不會只找到先檢查的那一方的錯誤。
        let mut forces: [&[Placement]; 2] = [&[], &[]];
        forces[side.index()] = &force;
        Game::new(map.clone(), forces, seed).map_err(Failure::BadDeployment)?;
        Ok((instance, force))
    })?;
    let [red, blue] = match settle(deployed, 0, &mut record) {
        Some(ready) => ready,
        None => return Ok(record),
    };
    record.forces = [red.1, blue.1];
    let mut instances: [Instance; 2] = [red.0, blue.0];
    record.init_fuel = [0, 1].map(|i| INIT_FUEL - instances[i].fuel_left());

    let [red, blue] = &record.forces;
    let mut game =
        Game::new(map.clone(), [red, blue], seed).map_err(|e| bug(format!("部署：{e:?}")))?;
    let outcome = loop {
        if let Some(outcome) = game.outcome() {
            break outcome;
        }
        let turn = game.turns_played() + 1;
        // 先取得雙方的命令再結算，任何一方都看不到對手這回合的命令。
        let ordered = both(|side| {
            let output = instances[side.index()].turn(&turn_input(&game, seed, side))?;
            Ok(decode_orders(&output).map_err(Failure::BadOutput)?)
        })?;
        record.scores = game.scores();
        let Some(orders) = settle(ordered, turn, &mut record) else {
            return Ok(record);
        };
        let events = game
            .step([&orders[0], &orders[1]])
            .map_err(|e| bug(format!("結算：{e:?}")))?;
        record.turns.push(TurnRecord {
            orders,
            events,
            state_hash: game.state_hash(),
            fuel: [0, 1].map(|i| TURN_FUEL - instances[i].fuel_left()),
        });
    };
    record.outcome = Some(outcome);
    record.winner = match outcome {
        Outcome::Headquarters(side) | Outcome::Score(side) => Some(side),
        Outcome::Draw => None,
    };
    record.scores = game.scores();
    Ok(record)
}

type PerSide<T> = [Result<T, Failure>; 2];

/// 對雙方各做一次。一方失敗時仍會執行另一方，才能判斷是不是同時失敗。
fn both<T>(mut f: impl FnMut(Side) -> Result<T, CallError>) -> Result<PerSide<T>, PlayError> {
    let mut run = |side| match f(side) {
        Ok(value) => Ok(Ok(value)),
        Err(CallError::Failure(failure)) => Ok(Err(failure)),
        Err(CallError::Infra(why)) => Err(PlayError::Infra(why)),
    };
    Ok([run(Side::Red)?, run(Side::Blue)?])
}

/// 雙方都成功時回傳結果，否則把勝負寫進紀錄。
fn settle<T>(results: PerSide<T>, turn: u32, record: &mut MatchRecord) -> Option<[T; 2]> {
    let failures = match results {
        [Ok(red), Ok(blue)] => return Some([red, blue]),
        failed => failed.map(Result::err),
    };
    record.winner = match &failures {
        [None, _] => Some(Side::Red),
        [_, None] => Some(Side::Blue),
        _ => None,
    };
    record.forfeits = failures.map(|f| f.map(|failure| Forfeit { turn, failure }));
    None
}

fn bug(why: String) -> PlayError {
    PlayError::Infra(Infra(why))
}
