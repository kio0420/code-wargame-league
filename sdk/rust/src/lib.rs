//! 用 Rust 寫指揮官的 SDK。從 `wargame new` 產生的範本開始最快，說明見 `sdk/README.md`。
//!
//! 1. 實作 [`Strategy`]：決定部署，以及每回合的命令。
//! 2. 用 [`commander!`] 匯出。
//! 3. 每回合建立一個 [`Field`]，它提供尋路、視野、補給、影響力，並避免友軍相撞。
mod commander;
mod field;
mod grid;

pub use bot_abi::{Turn, TurnCity, TurnWorks};
pub use commander::{Commander, Info, Strategy};
pub use field::{Field, INFLUENCE_RANGE, deploy, deploy_zone, front_first, power};
pub use game_core::{
    Command, Cover, DIRECTIONS, EnemyView, Hex, Kind, Map, Order, Placement, Side, Strike, Terrain,
    Unit, Works, damage, supply_area,
};
pub use grid::{Grid, Paths, neighbors};

#[doc(hidden)]
pub use commander::Bytes;
