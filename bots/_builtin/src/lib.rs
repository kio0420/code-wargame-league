//! 五個內建對手。全部是一般演算法，只使用指揮官該看得到的資訊。
//!
//! 每個策略都實作 [`wargame_sdk::Strategy`]，可以直接在原生環境執行（大量平衡測試），
//! 也可以用 SDK 的 `commander!` 編譯成和玩家相同的 WASM。
mod strategies;

use wargame_sdk::{Bytes, Commander};

pub use strategies::{Charge, Raider, Recruit, Staff, Turtle};

/// 依固定順序列出：檔名與顯示名稱。
pub const ALL: [(&str, &str); 5] = [
    ("recruit", "新兵"),
    ("charge", "衝鋒"),
    ("turtle", "烏龜"),
    ("raider", "斷糧"),
    ("staff", "參謀"),
];

/// 依 [`ALL`] 的檔名建立原生版本。
pub fn native(name: &str) -> Option<Box<dyn Bytes>> {
    Some(match name {
        "recruit" => Box::new(None::<Commander<Recruit>>),
        "charge" => Box::new(None::<Commander<Charge>>),
        "turtle" => Box::new(None::<Commander<Turtle>>),
        "raider" => Box::new(None::<Commander<Raider>>),
        "staff" => Box::new(None::<Commander<Staff>>),
        _ => return None,
    })
}
