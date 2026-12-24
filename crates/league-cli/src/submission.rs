//! 檢查提交的資料夾 `bots/<GitHub 帳號>/`。裡面的每個檔名、每個字都不可信。
//!
//! 只讀取，不執行也不編譯原始碼。
use std::{
    fs,
    path::{Path, PathBuf},
};

use bot_host::{MAX_WASM_BYTES, clean, is_hidden};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::project;

pub const MAX_MANIFEST: usize = 4 * 1024;
const MAX_NAME: usize = 24;
/// 原始碼資料夾以外可以有的檔案。
const TOP_LEVEL: [&str; 9] = [
    "manifest.toml",
    "bot.wasm",
    "Cargo.toml",
    "Cargo.lock",
    "tsconfig.json",
    "package.json",
    "package-lock.json",
    "README.md",
    "LICENSE",
];
/// 原始碼資料夾的上限，避免塞滿 repo。
const MAX_SOURCE_FILES: usize = 200;
const MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    format: u32,
    pub name: String,
    pub display_name: String,
    author: String,
    pub language: String,
    source: String,
    pub wasm_sha256: String,
    license: String,
    /// 作者聲明有沒有內嵌訓練出來的模型權重。平台無法自動驗證。
    trained_weights: bool,
}

pub fn parse(bytes: Vec<u8>) -> Result<Manifest, String> {
    let text = String::from_utf8(bytes).map_err(|_| "manifest.toml 不是 UTF-8 文字")?;
    toml::from_str(&text).map_err(|e| format!("manifest.toml：{}", clean(&e.to_string())))
}

/// 通過檢查時回傳 WASM 的大小與說明檔。
pub fn check(folder: &Path) -> Result<(usize, Manifest), String> {
    let checked = check_files(folder)?;
    let path = folder.join("bot.wasm");
    crate::precheck::check(path.to_str().ok_or("路徑不是 UTF-8 文字")?)?;
    Ok(checked)
}

/// 只檢查檔案，不編譯 WASM。
pub fn check_files(folder: &Path) -> Result<(usize, Manifest), String> {
    // 去掉結尾的斜線，否則下面會看到連結指向的資料夾，而不是連結本身。
    let folder: PathBuf = folder.components().collect();
    require_folder(&folder)?;
    let full = folder.canonicalize().map_err(|e| e.to_string())?;
    let account = full.file_name().and_then(|n| n.to_str()).unwrap_or("");
    check_account(account)?;

    let manifest = parse(read(&folder.join("manifest.toml"), MAX_MANIFEST)?)?;
    let hash = check_manifest(&manifest, account).map_err(|e| format!("manifest.toml：{e}"))?;

    let parts = source_parts(&manifest.source)?;
    let mut source = folder.clone();
    for part in &parts {
        source.push(part);
        require_folder(&source)?;
    }
    check_top_level(&folder, parts[0])?;
    check_source(&source)?;

    let wasm = read(&folder.join("bot.wasm"), MAX_WASM_BYTES)?;
    if sha256(&wasm) != hash {
        return Err("bot.wasm 和 manifest.toml 的 wasm_sha256 不符，請重新執行 build".into());
    }
    Ok((wasm.len(), manifest))
}

/// GitHub 帳號只含英數字與連字號，因此不可能指到其他資料夾。
pub fn check_account(name: &str) -> Result<(), String> {
    let ok = (1..=39).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-')
        && portable(name);
    ok.then_some(())
        .ok_or(format!("{name:?} 不是有效的 GitHub 帳號"))
}

pub fn sha256(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// 只讀取一般檔案，而且先確認大小。連結、裝置與具名管線都會拒絕。
pub fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let name = clean(&path.display().to_string());
    let meta = fs::symlink_metadata(path).map_err(|e| format!("無法讀取 {name}：{e}"))?;
    if !meta.is_file() {
        return Err(format!("無法讀取 {name}：不是一般檔案"));
    }
    if meta.len() > limit as u64 {
        return Err(format!("{name} 有 {} 位元組，上限 {limit}", meta.len()));
    }
    fs::read(path).map_err(|e| format!("無法讀取 {name}：{e}"))
}

/// 通過時回傳小寫的雜湊。
fn check_manifest(m: &Manifest, account: &str) -> Result<String, String> {
    let only = |s: &str, max: usize, extra: &str| {
        (1..=max).contains(&s.len())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    if m.format != 1 {
        return Err("format 必須是 1".into());
    }
    if !only(&m.name, 32, "-") || m.name.chars().any(|c| c.is_ascii_uppercase()) {
        return Err("name 只能用小寫英文、數字與連字號，最多 32 字".into());
    }
    // 網站顯示時仍然必須跳脫；這裡先擋下，是第二道防線。
    let bad = |c: char| c.is_control() || is_hidden(c) || "<>&\"'`\\".contains(c);
    let shown = &m.display_name;
    if shown.chars().any(bad) || shown.trim() != shown || shown.is_empty() {
        return Err("display_name 不可是空的，也不可含有 < > & 引號、反斜線或看不見的字元".into());
    }
    if shown.chars().count() > MAX_NAME {
        return Err(format!("display_name 最多 {MAX_NAME} 字"));
    }
    if m.author != account {
        return Err(format!("author 必須和資料夾名稱 {account} 相同"));
    }
    if !only(&m.language, 20, "+#-") {
        return Err("language 只能用英文、數字與 + # -，最多 20 字".into());
    }
    if !only(&m.license, 64, " .+-()") {
        return Err("license 必須是授權名稱，例如 MIT".into());
    }
    if m.trained_weights {
        return Err("一般組不接受內嵌訓練模型權重的指揮官".into());
    }
    let hash = m.wasm_sha256.to_ascii_lowercase();
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("wasm_sha256 必須是 64 個十六進位字元，由 wargame build 填入".into());
    }
    Ok(hash)
}

/// 把 `source` 拆成資料夾名稱。逐段只允許普通名稱，所以不可能跳出資料夾。
fn source_parts(source: &str) -> Result<Vec<&str>, String> {
    let parts: Vec<&str> = source.trim_end_matches('/').split('/').collect();
    if source.len() > 100 || !parts.iter().all(|p| plain_name(p)) {
        return Err("manifest.toml：source 必須是這個資料夾裡的相對路徑，例如 src/".into());
    }
    Ok(parts)
}

/// 任何作業系統都能安全建立的檔名。也不允許隱藏檔，以及會影響維護者工具的說明檔。
pub fn plain_name(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !["claude.md", "agents.md"].contains(&&*name.to_ascii_lowercase())
        && portable(name)
}

/// 這些名稱在 Windows 代表裝置，會讓所有 Windows 使用者無法下載 repo。
fn portable(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    let numbered = |p: &str| {
        let n = stem.strip_prefix(p);
        n.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    !["con", "prn", "aux", "nul"].contains(&&*stem) && !numbered("com") && !numbered("lpt")
}

fn require_folder(path: &Path) -> Result<(), String> {
    let name = clean(&path.display().to_string());
    let meta = fs::symlink_metadata(path).map_err(|e| format!("無法讀取 {name}：{e}"))?;
    let ok = meta.is_dir();
    ok.then_some(()).ok_or(format!("{name} 不是資料夾"))
}

fn check_top_level(folder: &Path, source: &str) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let name = name.to_string_lossy();
        // 本機編譯留下的資料夾不會被提交。
        let known =
            name == source || TOP_LEVEL.contains(&&*name) || project::GENERATED.contains(&&*name);
        if !known {
            return Err(format!(
                "不需要 {}，請移除或放進 {source}/。這裡只能有 {source}/ 和 {}",
                clean(&name),
                TOP_LEVEL.join("、")
            ));
        }
    }
    Ok(())
}

fn check_source(source: &Path) -> Result<(), String> {
    let (mut files, mut bytes) = (0, 0);
    let mut waiting = vec![source.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(&folder).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let shown = clean(&entry.path().display().to_string());
            if !entry.file_name().to_str().is_some_and(plain_name) {
                return Err(format!(
                    "{shown}：檔名只能用英文、數字與 . _ -，不可用 . 開頭"
                ));
            }
            // 不會跟隨連結。
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if meta.is_dir() {
                waiting.push(entry.path());
            } else if meta.is_file() {
                bytes += meta.len();
            } else {
                return Err(format!("{shown}：不可使用連結或特殊檔案"));
            }
            files += 1;
            if files > MAX_SOURCE_FILES || bytes > MAX_SOURCE_BYTES {
                return Err(format!(
                    "原始碼最多 {MAX_SOURCE_FILES} 個檔案，合計 {} MB",
                    MAX_SOURCE_BYTES >> 20
                ));
            }
        }
    }
    Ok(())
}
