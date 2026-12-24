//! 建立與編譯玩家的指揮官資料夾 `bots/<GitHub 帳號>/`。
//!
//! 只在玩家自己的電腦上執行。編譯原始碼會執行其中的任意程式，
//! 所以聯賽的檢查流程不可使用 `build`（SPEC 6.2）。
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::submission;

/// 編譯時產生、不會提交的資料夾。
pub const GENERATED: [&str; 2] = ["target", "node_modules"];
/// 範本的名稱，參賽前必須改掉。
pub const DEFAULT_NAME: &str = "my-bot";
pub const DEFAULT_DISPLAY_NAME: &str = "我的指揮官";

const RUST: [(&str, &str); 2] = [
    (
        "Cargo.toml",
        include_str!("../../../sdk/rust/template/Cargo.toml"),
    ),
    (
        "src/lib.rs",
        include_str!("../../../sdk/rust/template/src/lib.rs"),
    ),
];
const TYPESCRIPT: [(&str, &str); 2] = [
    (
        "tsconfig.json",
        include_str!("../../../sdk/assemblyscript/template/tsconfig.json"),
    ),
    (
        "src/index.ts",
        include_str!("../../../sdk/assemblyscript/template/src/index.ts"),
    ),
];

/// 從目前的資料夾往上找聯賽的根目錄。
pub fn root() -> Result<PathBuf, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    here.ancestors()
        .find(|p| p.join("sdk/rust/Cargo.toml").is_file())
        .map(Path::to_path_buf)
        .ok_or("請在聯賽的資料夾裡執行".into())
}

pub fn create(name: &str, language: &str) -> Result<(), String> {
    submission::check_account(name)?;
    let (language, files) = match language {
        "rust" => ("rust", RUST),
        "ts" | "assemblyscript" => ("assemblyscript", TYPESCRIPT),
        other => return Err(format!("不支援 {other}，請用 rust 或 ts")),
    };
    let folder = root()?.join("bots").join(name);
    if folder.exists() {
        return Err(format!("{} 已經存在", folder.display()));
    }
    let manifest = format!(
        r#"format = 1
name = "{DEFAULT_NAME}"
display_name = "{DEFAULT_DISPLAY_NAME}"
author = "{name}"
language = "{language}"
source = "src/"
wasm_sha256 = ""
license = "MIT"
# 有沒有內嵌訓練出來的模型權重。一般組必須是 false。
trained_weights = false
"#
    );
    for (path, text) in files.into_iter().chain([("manifest.toml", &*manifest)]) {
        let path = folder.join(path);
        let parent = path.parent().expect("在資料夾內");
        fs::create_dir_all(parent).map_err(|e| format!("無法建立 {}：{e}", parent.display()))?;
        fs::write(&path, text).map_err(|e| format!("無法寫入 {}：{e}", path.display()))?;
    }
    let source = files[1].0;
    println!("已建立 bots/{name}/，策略寫在 bots/{name}/{source}\n");
    if language == "assemblyscript" {
        println!("第一次使用先安裝編譯器：\n  npm ci --prefix sdk/assemblyscript\n");
    }
    println!("編譯：\n  cargo wargame build {name}\n");
    println!("對戰：\n  cargo wargame run bots/{name}/bot.wasm builtin:recruit");
    Ok(())
}

/// 編譯成 `bot.wasm`、檢查，並更新 `manifest.toml` 的雜湊。
pub fn build(name: &str) -> Result<(), String> {
    submission::check_account(name)?;
    let root = root()?;
    let folder = root.join("bots").join(name);
    let manifest_path = folder.join("manifest.toml");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|_| format!("沒有 bots/{name}/，先執行 cargo wargame new {name}"))?;
    let output = folder.join("bot.wasm");
    if folder.join("Cargo.toml").is_file() {
        let mut cargo = Command::new("cargo");
        cargo
            .current_dir(&folder)
            .args(["build", "--release", "--target", "wasm32-unknown-unknown"])
            .args(["--target-dir", "target"]);
        execute(cargo)?;
        let built = folder.join("target/wasm32-unknown-unknown/release");
        let wasm = fs::read_dir(&built)
            .map_err(|e| e.to_string())?
            .filter_map(|f| Some(f.ok()?.path()))
            .find(|p| p.extension().is_some_and(|e| e == "wasm"))
            .ok_or("Cargo.toml 必須有 [lib] crate-type = [\"cdylib\"]")?;
        fs::copy(wasm, &output).map_err(|e| e.to_string())?;
    } else {
        let compiler = "sdk/assemblyscript/node_modules/assemblyscript/bin/asc.js";
        if !root.join(compiler).is_file() {
            return Err("還沒安裝編譯器，先執行 npm ci --prefix sdk/assemblyscript".into());
        }
        let mut asc = Command::new("node");
        asc.current_dir(&root)
            .arg(compiler)
            .arg(format!("bots/{name}/src/index.ts"))
            .args(["-o", &format!("bots/{name}/bot.wasm")])
            // 中止時不呼叫平台函式；記憶體上限和沙箱相同（32 MB）。
            .args(["-O3", "--use", "abort=", "--maximumMemory", "512"]);
        execute(asc)?;
    }

    let wasm = submission::read(&output, bot_host::MAX_WASM_BYTES)?;
    let hash = submission::sha256(&wasm);
    let mut found = false;
    let lines: Vec<String> = manifest
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("wasm_sha256") {
                found = true;
                format!("wasm_sha256 = \"{hash}\"")
            } else {
                line.into()
            }
        })
        .collect();
    if !found {
        return Err("manifest.toml 缺少 wasm_sha256 這一行".into());
    }
    fs::write(&manifest_path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    println!(
        "完成：bots/{name}/bot.wasm（{} 位元組），檢查通過",
        wasm.len()
    );
    Ok(())
}

fn execute(mut command: Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err("編譯失敗，請看上面的訊息".into()),
        Err(e) => Err(format!("無法執行 {program}，請確認已經安裝：{e}")),
    }
}
