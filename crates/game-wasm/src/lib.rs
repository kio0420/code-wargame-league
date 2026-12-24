//! 瀏覽器版引擎。規則全部在 game-core，這裡只做 JSON 轉換、尋路與練習對手。

#[cfg(target_arch = "wasm32")]
mod abi;
mod api;
mod lesson;
mod path;
mod practice;
mod viewer;

pub use api::Session;
