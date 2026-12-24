//! 在 Wasmtime 沙箱裡執行指揮官，並讓兩個指揮官打完一場。
//!
//! 指揮官的檔案、記憶體內容與回傳值全部不可信。這裡的錯誤分兩種，不可混用：
//! - [`Failure`]：指揮官自己造成，相同輸入必定重現，判負。
//! - [`Infra`]：機器造成（逾時、系統記憶體不足），不判負，該場重跑。

pub use bot_input::{init_input, turn_input};

mod play;
mod sandbox;

pub use play::{Forfeit, MatchRecord, PlayError, TurnRecord, play};
pub use sandbox::{
    CallError, Commander, Failure, INIT_FUEL, Infra, Instance, MAX_MEMORY, MAX_TABLE_ELEMENTS,
    MAX_TABLES, MAX_WASM_BYTES, Sandbox, TURN_FUEL, clean, is_hidden,
};
