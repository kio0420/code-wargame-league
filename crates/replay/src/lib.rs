//! 重播檔。只存部署、種子與命令，由規則引擎重算整場，格式見 `docs/REPLAY.md`。
//!
//! 檔案可能來自任何人：解碼器遇到任何位元組都只會回傳錯誤，不會 panic。
mod format;
mod playback;
mod report;

pub use format::{Error, MAX_BYTES, Reason, Replay};
pub use playback::{Mismatch, Playback};
pub use report::{CITY_VALUE, Diagnosis, Moment, Report, advantage};

use sha2::{Digest, Sha256};

/// 每隔幾回合記錄一次狀態雜湊。最後一回合一定會記錄。
pub const CHECK_EVERY: u32 = 10;

/// 重播編號：檔案 SHA-256 的前 16 個位元組。內容有任何改變，編號就不同，
/// 所以只要編號來自可信的地方（例如固定網址或賽果），就能確認檔案沒有被竄改。
pub fn id(file: &[u8]) -> String {
    let hash = Sha256::digest(file);
    hash.iter().take(16).map(|b| format!("{b:02x}")).collect()
}
