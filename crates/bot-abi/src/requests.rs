//! 平台送給指揮官的輸入。陣營一律以「己方、敵方」表示。
use alloc::vec::Vec;

use game_core::{
    BUDGET, DEPLOY_RADIUS, ENGINE_VERSION, EnemyView, Hex, MAX_TURNS, Map, Observation, Side,
    Terrain, Unit, Works,
};

use crate::wire::{DecodeError, Message, Reader, Writer};

/// 開局資訊，只送一次。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Init {
    pub engine_version: u32,
    pub side: Side,
    pub max_turns: u16,
    pub budget: u32,
    pub deploy_radius: u8,
    /// 指揮官專用的種子，和戰鬥亂數無關。
    pub seed: u64,
    pub width: u8,
    pub height: u8,
    pub own_hq: Hex,
    pub enemy_hq: Hex,
    /// 由左到右、由上到下。
    pub terrain: Vec<Terrain>,
}

const TERRAINS: [Terrain; 6] = [
    Terrain::Plain,
    Terrain::Forest,
    Terrain::Mountain,
    Terrain::River,
    Terrain::Road,
    Terrain::City,
];

impl Init {
    pub fn new(map: &Map, side: Side, seed: u64) -> Self {
        Init {
            engine_version: ENGINE_VERSION,
            side,
            max_turns: MAX_TURNS as u16,
            budget: BUDGET,
            deploy_radius: DEPLOY_RADIUS as u8,
            seed,
            width: map.width(),
            height: map.height(),
            own_hq: map.hq(side),
            enemy_hq: map.hq(side.enemy()),
            terrain: (0..map.height())
                .flat_map(|r| (0..map.width()).map(move |c| Hex::from_offset(c, r)))
                .map(|h| map.terrain(h).expect("在地圖內"))
                .collect(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new(Message::Init);
        w.u32(self.engine_version);
        w.u8(self.side as u8);
        w.u8(self.deploy_radius);
        w.u16(self.max_turns);
        w.u32(self.budget);
        w.u64(self.seed);
        w.cell(self.own_hq);
        w.cell(self.enemy_hq);
        w.u8(self.width);
        w.u8(self.height);
        for &t in &self.terrain {
            w.u8(t as u8);
        }
        w.finish()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader::new(bytes, Message::Init)?;
        let engine_version = r.u32()?;
        let side = if r.flag()? { Side::Blue } else { Side::Red };
        let deploy_radius = r.u8()?;
        let max_turns = r.u16()?;
        let budget = r.u32()?;
        let seed = r.u64()?;
        let own_hq = r.cell()?;
        let enemy_hq = r.cell()?;
        let width = r.u8()?;
        let height = r.u8()?;
        let terrain = r.list(usize::from(width) * usize::from(height), |r| {
            let code = r.u8()?;
            TERRAINS
                .into_iter()
                .find(|&t| t as u8 == code)
                .ok_or(DecodeError::BadValue)
        })?;
        r.finish()?;
        Ok(Init {
            engine_version,
            side,
            max_turns,
            budget,
            deploy_radius,
            seed,
            width,
            height,
            own_hq,
            enemy_hq,
            terrain,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnCity {
    pub pos: Hex,
    /// 最後一次看到時的控制者。
    pub owner: Option<Side>,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnWorks {
    pub pos: Hex,
    /// 最後一次看到時的狀態。
    pub works: Works,
    pub visible: bool,
}

/// 每回合的輸入，內容等於引擎的 `Observation` 加上這回合的種子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// 即將下令的回合，從 1 開始。
    pub turn: u16,
    pub seed: u64,
    pub own_score: u32,
    pub enemy_score: u32,
    pub units: Vec<Unit>,
    pub enemies: Vec<EnemyView>,
    pub cities: Vec<TurnCity>,
    pub works: Vec<TurnWorks>,
}

const BLOCKED: u8 = 1;

impl Turn {
    pub fn new(view: &Observation, side: Side, seed: u64) -> Self {
        Turn {
            turn: view.turn as u16,
            seed,
            own_score: view.scores[side.index()],
            enemy_score: view.scores[side.enemy().index()],
            units: view.units.clone(),
            enemies: view.enemies.clone(),
            cities: view
                .cities
                .iter()
                .map(|c| TurnCity {
                    pos: c.pos,
                    owner: c.last_known_owner,
                    visible: c.visible,
                })
                .collect(),
            works: view
                .works
                .iter()
                .map(|w| TurnWorks {
                    pos: w.pos,
                    works: w.last_known,
                    visible: w.visible,
                })
                .collect(),
        }
    }

    /// `side` 是收到這份輸入的一方。
    pub fn encode(&self, side: Side) -> Vec<u8> {
        let mut w = Writer::new(Message::Turn);
        w.u16(self.turn);
        w.u64(self.seed);
        w.u32(self.own_score);
        w.u32(self.enemy_score);
        w.count(self.units.len());
        for u in &self.units {
            w.u16(u.id);
            w.u8(u.kind as u8);
            w.cell(u.pos);
            w.u16(u.hp as u16);
            w.u16(u.cut_turns as u16);
            w.u8(if u.blocked { BLOCKED } else { 0 });
        }
        w.count(self.enemies.len());
        for e in &self.enemies {
            w.u16(e.id);
            w.u8(e.kind as u8);
            w.cell(e.pos);
            w.u16(e.hp as u16);
        }
        w.count(self.cities.len());
        for c in &self.cities {
            w.cell(c.pos);
            w.u8(match c.owner {
                None => 0,
                Some(s) if s == side => 1,
                Some(_) => 2,
            });
            w.u8(u8::from(c.visible));
        }
        w.count(self.works.len());
        for k in &self.works {
            w.cell(k.pos);
            w.u8(k.works.fort);
            w.u8(u8::from(k.works.bridge));
            w.u8(u8::from(k.visible));
        }
        w.finish()
    }

    pub fn decode(bytes: &[u8], side: Side) -> Result<Self, DecodeError> {
        let mut r = Reader::new(bytes, Message::Turn)?;
        let turn = r.u16()?;
        let seed = r.u64()?;
        let own_score = r.u32()?;
        let enemy_score = r.u32()?;
        let count = r.u16()?;
        let units = r.list(count.into(), |r| {
            Ok(Unit {
                id: r.u16()?,
                kind: r.kind()?,
                pos: r.cell()?,
                hp: r.u16()?.into(),
                cut_turns: r.u16()?.into(),
                blocked: r.flag()?,
            })
        })?;
        let count = r.u16()?;
        let enemies = r.list(count.into(), |r| {
            Ok(EnemyView {
                id: r.u16()?,
                kind: r.kind()?,
                pos: r.cell()?,
                hp: r.u16()?.into(),
            })
        })?;
        let count = r.u16()?;
        let cities = r.list(count.into(), |r| {
            Ok(TurnCity {
                pos: r.cell()?,
                owner: match r.u8()? {
                    0 => None,
                    1 => Some(side),
                    2 => Some(side.enemy()),
                    _ => return Err(DecodeError::BadValue),
                },
                visible: r.flag()?,
            })
        })?;
        let count = r.u16()?;
        let works = r.list(count.into(), |r| {
            Ok(TurnWorks {
                pos: r.cell()?,
                works: Works {
                    fort: r.u8()?,
                    bridge: r.flag()?,
                },
                visible: r.flag()?,
            })
        })?;
        r.finish()?;
        Ok(Turn {
            turn,
            seed,
            own_score,
            enemy_score,
            units,
            enemies,
            cities,
            works,
        })
    }
}
