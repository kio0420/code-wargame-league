#![allow(dead_code)]
use bot_abi::{encode_force, encode_orders};
use bot_host::*;
use game_core::*;

/// 測試用指揮官的各個部分，以 WAT 撰寫，不必安裝編譯器就能測試沙箱。
pub struct Bot {
    pub memory: &'static str,
    pub extra: String,
    pub alloc: String,
    pub init: String,
    pub turn: String,
    pub force: Vec<u8>,
    pub orders: Vec<u8>,
}

pub const FORCE_AT: usize = 1024;
pub const ORDERS_AT: usize = 2048;

pub fn at(c: u8, r: u8) -> Hex {
    Hex::from_offset(c, r)
}

pub fn map() -> Map {
    // 兩個總部之間沒有障礙，相距 8 格。
    Map::parse(". . . . . . . . .\n R . . . . . . . B\n. . . . . . . . .").unwrap()
}

fn give(at: usize, length: usize) -> String {
    format!("(i64.const {})", ((at as u64) << 32) | length as u64)
}

impl Default for Bot {
    fn default() -> Self {
        Self::new(at(0, 1), &[])
    }
}

impl Bot {
    /// 在 `pos` 放一個步兵，之後每回合都送出同樣的命令。
    pub fn new(pos: Hex, orders: &[Order]) -> Self {
        let kind = Kind::Infantry;
        let force = encode_force(&[Placement { kind, pos }]);
        let orders = encode_orders(orders);
        Bot {
            memory: "(memory (export \"memory\") 2)",
            extra: String::new(),
            alloc: "(i32.const 65536)".into(),
            init: give(FORCE_AT, force.len()),
            turn: give(ORDERS_AT, orders.len()),
            force,
            orders,
        }
    }

    pub fn wasm(&self) -> Vec<u8> {
        let hex = |b: &[u8]| b.iter().map(|b| format!("\\{b:02x}")).collect::<String>();
        let Bot {
            memory,
            extra,
            alloc,
            init,
            turn,
            ..
        } = self;
        let (force, orders) = (hex(&self.force), hex(&self.orders));
        wat::parse_str(format!(
            r#"(module {memory} {extra}
                (data (i32.const {FORCE_AT}) "{force}")
                (data (i32.const {ORDERS_AT}) "{orders}")
                (func (export "alloc") (param i32) (result i32) {alloc})
                (func (export "init") (param i32 i32) (result i64) {init})
                (func (export "turn") (param i32 i32) (result i64) {turn}))"#
        ))
        .unwrap()
    }
}

pub fn red() -> Bot {
    Bot::new(at(0, 1), &[])
}

pub fn blue() -> Bot {
    Bot::new(at(8, 1), &[])
}

pub fn fight(bots: [&Bot; 2]) -> Result<MatchRecord, PlayError> {
    let sandbox = Sandbox::new().unwrap();
    let [r, b] = bots.map(|b| sandbox.load(&b.wasm()).unwrap());
    play(&sandbox, &map(), [&r, &b], 7)
}

/// 讓 `red` 對上正常的藍方，確認它因為預期的原因落敗。
pub fn red_fails(red: &Bot, turn: u32, failure: Failure) {
    let record = fight([red, &blue()]).unwrap();
    assert_eq!(record.forfeits, [Some(Forfeit { turn, failure }), None]);
    assert_eq!((record.winner, record.outcome), (Some(Side::Blue), None));
}
