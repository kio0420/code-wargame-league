//! 建立與編譯玩家的指揮官資料夾 `bots/<GitHub 帳號>/`。
//!
//! 只在玩家自己的電腦上執行。編譯原始碼會執行其中的任意程式，
//! 所以聯賽的檢查流程不可使用 `build`（SPEC 6.2）。
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use sha2::{Digest, Sha256};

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
fn root() -> Result<PathBuf, String> {
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    here.ancestors()
        .find(|p| p.join("sdk/rust/Cargo.toml").is_file())
        .map(Path::to_path_buf)
        .ok_or("請在聯賽的資料夾裡執行".into())
}

/// GitHub 帳號只含英數字與連字號，因此不可能指到其他資料夾。
fn check_name(name: &str) -> Result<(), String> {
    let ok = (1..=39).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.starts_with('-');
    ok.then_some(())
        .ok_or(format!("{name:?} 不是有效的 GitHub 帳號"))
}

pub fn create(name: &str, language: &str) -> Result<(), String> {
    check_name(name)?;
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
name = "my-bot"
display_name = "我的指揮官"
author = "{name}"
language = "{language}"
source = "src/"
wasm_sha256 = ""
license = "MIT"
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
    check_name(name)?;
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

    let path = output.to_str().ok_or("路徑不是 UTF-8 文字")?;
    crate::precheck::check(path)?;
    let wasm = fs::read(&output).map_err(|e| e.to_string())?;
    let hash: String = Sha256::digest(&wasm)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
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
