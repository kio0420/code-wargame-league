use game_core::{Command, Hex, Kind, MAX_TURNS, Order, Placement};

use crate::CHECK_EVERY;

const MAGIC: &[u8; 4] = b"CWLR";
const VERSION: u8 = 1;
/// 實際上最大約 100 KB。
pub const MAX_BYTES: usize = 256 * 1024;
/// 最快的偵察兵沿著道路一回合走 10 格，所以第 11 步一定不合法，後面的內容不影響結果。
const MAX_STEPS: usize = 11;

const MOVE: u8 = 1;
const ATTACK: u8 = 2;
const FORTIFY: u8 = 3;
const BUILD_BRIDGE: u8 = 4;
/// 同一單位收到多個命令，全部作廢。
const DUPLICATE: u8 = 5;

/// 指揮官失敗的原因，只存種類，不存可能含有不可信文字的訊息。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reason {
    OutOfFuel = 1,
    Crashed = 2,
    StackOverflow = 3,
    TooMuchMemory = 4,
    BadOutput = 5,
    BadDeployment = 6,
}

impl Reason {
    const ALL: [Reason; 6] = [
        Reason::OutOfFuel,
        Reason::Crashed,
        Reason::StackOverflow,
        Reason::TooMuchMemory,
        Reason::BadOutput,
        Reason::BadDeployment,
    ];

    /// 給 JSON 使用的名稱。
    pub fn key(self) -> &'static str {
        match self {
            Reason::OutOfFuel => "out_of_fuel",
            Reason::Crashed => "crashed",
            Reason::StackOverflow => "stack_overflow",
            Reason::TooMuchMemory => "too_much_memory",
            Reason::BadOutput => "bad_output",
            Reason::BadDeployment => "bad_deployment",
        }
    }
}

/// 陣列一律依紅、藍排列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub engine_version: u32,
    pub map_hash: u64,
    pub seed: u64,
    /// 中途失敗的一方。失敗發生在最後一個完整回合之後，部署失敗時沒有任何回合。
    pub forfeits: [Option<Reason>; 2],
    pub forces: [Vec<Placement>; 2],
    /// 每回合雙方的命令，已經精簡過，見 [`tidy`]。
    pub turns: Vec<[Vec<Order>; 2]>,
    /// 開局、每 10 回合與最後一回合的狀態雜湊。
    pub checks: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    NotAReplay,
    UnsupportedVersion(u8),
    Damaged,
}

/// 第 `turn` 回合結束後要不要記錄雜湊；0 代表開局。
pub(crate) fn is_check(turn: u32, last: u32) -> bool {
    turn.is_multiple_of(CHECK_EVERY) || turn == last
}

/// 去掉不影響結果的內容，讓惡意指揮官無法灌大重播檔。
///
/// 保留每個單位最多一項，依編號排序：不存在的單位、待命都捨去，重複命令合併成
/// 剛好兩個待命，過長的路徑截斷。結算結果與存活單位的不合法原因都不變。
pub(crate) fn tidy(orders: &[Order], units: usize) -> Vec<Order> {
    let mut tidy = vec![];
    for unit in 0..units as u16 {
        let mut own = orders.iter().filter(|o| o.unit == unit);
        let (Some(first), second) = (own.next(), own.next()) else {
            continue;
        };
        let hold = Order {
            unit,
            command: Command::Hold,
        };
        match &first.command {
            _ if second.is_some() => tidy.extend([hold.clone(), hold]),
            Command::Hold => {}
            Command::Move(path) => tidy.push(Order {
                unit,
                command: Command::Move(path[..path.len().min(MAX_STEPS)].to_vec()),
            }),
            _ => tidy.push(first.clone()),
        }
    }
    tidy
}

impl Replay {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.push(VERSION);
        out.extend(self.engine_version.to_le_bytes());
        out.extend(self.map_hash.to_le_bytes());
        out.extend(self.seed.to_le_bytes());
        out.extend(self.forfeits.map(|r| r.map_or(0, |r| r as u8)));
        for force in &self.forces {
            out.push(force.len() as u8);
            for p in force {
                out.push(p.kind as u8);
                out.extend(offset(p.pos));
            }
        }
        out.push(self.turns.len() as u8);
        let last = self.turns.len() as u32;
        let mut checks = self.checks.iter();
        let mut check = |out: &mut Vec<u8>, turn| {
            if is_check(turn, last) {
                out.extend(checks.next().copied().unwrap_or(0).to_le_bytes());
            }
        };
        check(&mut out, 0);
        for (n, turn) in (1..).zip(&self.turns) {
            turn.iter()
                .for_each(|orders| encode_orders(&mut out, orders));
            check(&mut out, n);
        }
        out
    }

    /// 只接受 `encode` 會產生的寫法，所以同一場不會有兩個不同的編號。
    pub fn decode(file: &[u8]) -> Result<Self, Error> {
        if file.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let rest = file.strip_prefix(MAGIC).ok_or(Error::NotAReplay)?;
        let mut r = Reader(rest);
        match r.u8()? {
            VERSION => {}
            other => return Err(Error::UnsupportedVersion(other)),
        }
        let engine_version = u32::from_le_bytes(r.take()?);
        let map_hash = r.u64()?;
        let seed = r.u64()?;
        let forfeits = [r.reason()?, r.reason()?];
        let forces = [r.force()?, r.force()?];
        let last = u32::from(r.u8()?);
        if last > MAX_TURNS {
            return Err(Error::Damaged);
        }
        let mut turns = vec![];
        let mut checks = vec![r.u64()?];
        for n in 1..=last {
            turns.push([r.orders(forces[0].len())?, r.orders(forces[1].len())?]);
            if is_check(n, last) {
                checks.push(r.u64()?);
            }
        }
        if !r.0.is_empty() {
            return Err(Error::Damaged);
        }
        Ok(Replay {
            engine_version,
            map_hash,
            seed,
            forfeits,
            forces,
            turns,
            checks,
        })
    }
}

fn offset(h: Hex) -> [u8; 2] {
    [(h.q + h.r.div_euclid(2)) as u8, h.r as u8]
}

fn encode_orders(out: &mut Vec<u8>, orders: &[Order]) {
    let count_at = out.len();
    out.push(0);
    let mut previous = None;
    for o in orders {
        // `tidy` 之後，待命只會成對出現，代表重複命令。
        if previous == Some(o.unit) {
            continue;
        }
        previous = Some(o.unit);
        out[count_at] += 1;
        out.push(o.unit as u8);
        match &o.command {
            Command::Hold => out.push(DUPLICATE),
            Command::Move(path) => {
                out.extend([MOVE, path.len() as u8]);
                path.iter().for_each(|&h| out.extend(offset(h)));
            }
            Command::Attack(at) => {
                out.push(ATTACK);
                out.extend(offset(*at));
            }
            Command::Fortify => out.push(FORTIFY),
            Command::BuildBridge(at) => {
                out.push(BUILD_BRIDGE);
                out.extend(offset(*at));
            }
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (first, rest) = self.0.split_first_chunk().ok_or(Error::Damaged)?;
        self.0 = rest;
        Ok(*first)
    }

    fn u8(&mut self) -> Result<u8, Error> {
        self.take::<1>().map(|[b]| b)
    }

    fn u64(&mut self) -> Result<u64, Error> {
        self.take().map(u64::from_le_bytes)
    }

    fn cell(&mut self) -> Result<Hex, Error> {
        self.take().map(|[c, r]| Hex::from_offset(c, r))
    }

    fn reason(&mut self) -> Result<Option<Reason>, Error> {
        match self.u8()? {
            0 => Ok(None),
            code => {
                let known = Reason::ALL.into_iter().find(|&r| r as u8 == code);
                known.map(Some).ok_or(Error::Damaged)
            }
        }
    }

    fn force(&mut self) -> Result<Vec<Placement>, Error> {
        (0..self.u8()?)
            .map(|_| {
                let code = self.u8()?;
                let kind = Kind::ALL.into_iter().find(|&k| k as u8 == code);
                Ok(Placement {
                    kind: kind.ok_or(Error::Damaged)?,
                    pos: self.cell()?,
                })
            })
            .collect()
    }

    fn orders(&mut self, units: usize) -> Result<Vec<Order>, Error> {
        let mut orders = vec![];
        let mut next = 0;
        for _ in 0..self.u8()? {
            let unit = u16::from(self.u8()?);
            if unit < next || usize::from(unit) >= units {
                return Err(Error::Damaged);
            }
            next = unit + 1;
            let command = match self.u8()? {
                DUPLICATE => {
                    let command = Command::Hold;
                    orders.push(Order { unit, command });
                    Command::Hold
                }
                MOVE => {
                    let steps = self.u8()?;
                    if usize::from(steps) > MAX_STEPS {
                        return Err(Error::Damaged);
                    }
                    Command::Move((0..steps).map(|_| self.cell()).collect::<Result<_, _>>()?)
                }
                ATTACK => Command::Attack(self.cell()?),
                FORTIFY => Command::Fortify,
                BUILD_BRIDGE => Command::BuildBridge(self.cell()?),
                _ => return Err(Error::Damaged),
            };
            orders.push(Order { unit, command });
        }
        Ok(orders)
    }
}
