//! 指揮官與平台之間的二進位格式，說明見 `docs/ABI.md`。
//!
//! 所有解碼函式都把輸入當成不可信資料：任何位元組都只會得到 `Err`，不會 panic，
//! 也不會依照輸入宣稱的數量預先配置記憶體。
#![no_std]

extern crate alloc;

mod orders;
mod requests;
mod wire;

pub use orders::{decode_force, decode_orders, encode_force, encode_orders};
pub use requests::{Init, Turn, TurnCity, TurnWorks};
pub use wire::DecodeError;

pub const ABI_VERSION: u8 = 1;

/// 指揮官一次輸出（部署或命令）的上限。
pub const MAX_OUTPUT: usize = 16 * 1024;
