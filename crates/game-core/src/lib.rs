//! 程式兵推聯賽的規則引擎。規則說明見 `docs/RULES.md`。
//!
//! 使用 `no_std`，因此編譯器會直接擋下檔案、網路、系統時間與 `HashMap`。
#![no_std]
#![deny(clippy::float_arithmetic, clippy::disallowed_types)]

extern crate alloc;

mod combat;
mod game;
mod hex;
mod map;
mod movement;
mod rng;
mod unit;
mod view;
mod works;

pub use combat::{Cover, ROLL_MAX, ROLL_MIN, Strike, damage};
pub use game::{
    BUDGET, CITY_POINTS, Command, DEPLOY_RADIUS, Event, Game, GameOver, HQ_HOLD_TURNS,
    InvalidReason, MAX_TURNS, Order, Outcome, SetupError,
};
pub use hex::{DIRECTIONS, Hex};
pub use map::{MAX_MAP_SIDE, Map, MapError, Terrain};
pub use unit::{Kind, Placement, Side, Unit, UnitRef};
pub use view::{CityView, EnemyView, Observation, WorksView};
pub use works::{
    ENGINEER_FORT_LEVEL, FORT_LEVEL, STARVE_AFTER, STARVE_PERCENT, SUPPLY_RANGE, WEAKENED_AFTER,
    WEAKENED_ATTACK, Works, fort_guard, supply_area, supply_cost,
};

/// 規則版本。任何會改變對戰結果的修改都必須提升。
pub const ENGINE_VERSION: u32 = 2;
