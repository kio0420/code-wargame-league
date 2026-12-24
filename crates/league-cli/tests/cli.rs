use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{Duration, Instant},
};

use game_core::{Hex, Kind, Placement};
use sha2::Digest;

fn wargame(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wargame"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn folder(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&path).unwrap();
    path
}

/// 部署一個步兵後一直待命的指揮官。`extra` 是額外的函式。
fn bot(name: &str, (col, row): (u8, u8), extra: &str) -> String {
    let pos = Hex::from_offset(col, row);
    let kind = Kind::Infantry;
    let force = bot_abi::encode_force(&[Placement { kind, pos }]);
    let hex: String = force.iter().map(|b| format!("\\{b:02x}")).collect();
    let wasm = wat::parse_str(format!(
        r#"(module (memory (export "memory") 2) {extra}
            (data (i32.const 0) "{hex}")
            (data (i32.const 64) "CWL\01\04\00\00\00\00\00")
            (func (export "alloc") (param i32) (result i32) i32.const 65536)
            (func (export "init") (param i32 i32) (result i64) i64.const {})
            (func (export "turn") (param i32 i32) (result i64) i64.const 0x40_0000000a))"#,
        force.len()
    ))
    .unwrap();
    let path = folder("bots").join(format!("{name}.wasm"));
    fs::write(&path, wasm).unwrap();
    path.to_str().unwrap().into()
}

fn headquarters() -> [(u8, u8); 2] {
    let map = game_core::Map::parse(include_str!("../../../maps/valley.txt")).unwrap();
    game_core::Side::ALL.map(|s| {
        let h = map.hq(s);
        ((h.q + h.r.div_euclid(2)) as u8, h.r as u8)
    })
}

#[test]
fn runs_dumps_and_decodes_a_match() {
    let [r, b] = headquarters();
    let (red, blue) = (bot("run-red", r, ""), bot("run-blue", b, ""));
    let out = wargame(&["run", &red, &blue, "--seed", "5"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("回合：120"));

    let dir = folder("dump");
    let args = [
        "run",
        &red,
        &blue,
        "--json",
        "--dump",
        dir.to_str().unwrap(),
    ];
    let first = wargame(&args);
    assert_eq!(
        first.stdout,
        wargame(&args).stdout,
        "相同種子的紀錄必須相同"
    );
    let record: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(record["turns"].as_array().unwrap().len(), 120);

    for (file, kind) in [
        ("000-blue-input.bin", "init"),
        ("000-blue-output.bin", "force"),
        ("120-red-input.bin", "turn"),
        ("120-red-output.bin", "orders"),
    ] {
        let out = wargame(&["decode", dir.join(file).to_str().unwrap()]);
        let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value["type"], kind);
    }
}

#[test]
fn problems_are_reported_without_a_panic() {
    let good = bot("good", headquarters()[0], "");
    let junk = folder("bots").join("junk.wasm");
    fs::write(&junk, "<script>").unwrap();
    let junk = junk.to_str().unwrap();
    for (args, expected) in [
        (vec!["check", junk], "不是可接受的 WASM"),
        (vec!["run", &good, junk], "不是可接受的 WASM"),
        (vec!["check", "沒有這個檔案"], "無法讀取"),
        (vec!["run", &good], "兩個指揮官"),
        (vec!["run", &good, &good, "--seed", "x"], "--seed"),
        (vec!["decode", junk], "不是聯賽的二進位訊息"),
        (vec!["nope"], "看不懂的指令"),
        (vec!["run", &good, "builtin:nobody"], "沒有內建對手"),
    ] {
        let out = wargame(&args);
        let error = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(error.contains(expected), "{args:?}: {error}");
        assert!(!error.contains("panicked"), "{error}");
    }
    assert!(wargame(&["check", &good]).status.success());
}

#[test]
fn builtin_bots_need_no_files() {
    let names = text(&wargame(&["builtin"]).stdout);
    let names: Vec<&str> = names.lines().filter_map(|l| l.split(' ').next()).collect();
    assert_eq!(names.len(), 5);
    for name in names {
        let out = wargame(&["run", name, "builtin:recruit"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert!(!text(&out.stdout).contains("失敗"), "{}", text(&out.stdout));
    }
}

/// 大小合法、編譯卻要好幾分鐘的檔案，必須在時限內被強制結束。
#[test]
fn compile_bombs_are_stopped() {
    let nest = format!(
        "{} (local.set 1 (i32.add (local.get 1) (local.get 2))) {}",
        "(loop ".repeat(200),
        (0..200)
            .map(|i| format!(
                "(br_if 0 (local.get {})) (local.set {} (local.get {})))",
                i % 50,
                i % 49,
                i % 48
            ))
            .collect::<String>()
    );
    let bomb = format!("(func (local {}) {})", "i32 ".repeat(50), nest.repeat(300));
    let path = bot("bomb", (0, 0), &bomb);
    assert!(fs::metadata(&path).unwrap().len() < 1024 * 1024);
    let begun = Instant::now();
    let out = wargame(&["check", &path]);
    assert!(
        text(&out.stderr).contains("編譯超過") || text(&out.stderr).contains("記憶體，拒絕"),
        "{}",
        text(&out.stderr)
    );
    assert!(begun.elapsed() < Duration::from_secs(20));
}

#[test]
fn project_names_cannot_leave_the_bots_folder() {
    for name in [
        "../evil", "a/b", "a\\b", "..", "", "-x", "_builtin", "中文", "con", "COM1",
    ] {
        for command in ["new", "build"] {
            let output = wargame(&[command, name]);
            assert!(!output.status.success(), "{command} {name}");
            assert!(text(&output.stderr).contains("不是有效的 GitHub 帳號"));
        }
    }
}

/// 建立一份可以通過檢查的提交，再由各測試改壞。
fn submission(name: &str, manifest: impl Fn(String) -> String) -> PathBuf {
    let dir = folder("submissions").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), "// 策略").unwrap();
    fs::copy(
        bot(&format!("submission-{name}"), headquarters()[0], ""),
        dir.join("bot.wasm"),
    )
    .unwrap();
    let hash: String = sha2::Sha256::digest(fs::read(dir.join("bot.wasm")).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let text = format!(
        r#"format = 1
name = "north-wind"
display_name = "北風 ⚔️"
author = "{name}"
language = "rust"
source = "src/"
wasm_sha256 = "{hash}"
license = "MIT"
trained_weights = false
"#
    );
    fs::write(dir.join("manifest.toml"), manifest(text)).unwrap();
    dir
}

fn refused(dir: &std::path::Path, expected: &str) {
    let out = wargame(&["check", dir.to_str().unwrap()]);
    let error = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{error}");
    assert!(error.contains(expected), "{error}");
    assert!(!error.contains("panicked"), "{error}");
    let hidden = |c: char| (c.is_control() && c != '\n') || bot_host::is_hidden(c);
    assert!(!error.contains(hidden), "{error:?}");
}

#[test]
fn hostile_manifests_are_refused() {
    let good = submission("good-bot", |m| m);
    let out = wargame(&["check", good.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));

    let change = |from: &str, to: &str, expected: &str| {
        let dir = submission("evil-bot", |m| {
            assert!(m.contains(from));
            m.replace(from, to)
        });
        refused(&dir, expected);
    };
    // 顯示名稱夾帶 HTML、指令碼、控制碼、反向文字，或是過長。
    for name in [
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "a&lt;b",
        r#"\" onclick=\"x"#,
        "' onclick='x",
        "`id`",
        r"\u001b[2J",
        r"a\u202Eb",
        r"a\u200Bb",
        r"a\nb",
        " ",
        "",
    ] {
        change("北風 ⚔️", name, "display_name");
    }
    change("北風 ⚔️", &"長".repeat(25), "display_name");
    // 路徑試圖跳出資料夾。
    for path in [
        "../other-bot/src",
        "src/../../other-bot",
        "/etc",
        "..",
        ".",
        "",
        "/",
        "src//..",
        r"..\\other",
        r"C:\\Windows",
        "C:/Windows",
        "~/x",
        r"src\u0000",
        "$(id)",
    ] {
        change("src/", path, "source 必須是");
    }
    change("src/", "missing/", "無法讀取");
    change("src/", "manifest.toml", "不是資料夾");
    // 其他欄位。
    change("evil-bot", "someone-else", "author");
    change("north-wind", "../x", "name 只能");
    change(r#""rust""#, r#""rust; rm -rf /""#, "language");
    change("MIT", "<b>", "license");
    change("weights = false", "weights = true", "模型權重");
    change("trained_weights = false\n", "", "trained_weights");
    change("format = 1", "format = 2", "format");
    change("format = 1", "format = 1\nadmin = true", "unknown field");
    change("format = 1", "format = 1\nformat = 1", "duplicate key");
    change("license = \"MIT\"\n", "", "license");
    change("format = 1", "\u{1b}[2J\u{202e} = 1", "manifest.toml");
    change("format = 1", &"[".repeat(3000), "manifest.toml");
    change("MIT", &"x".repeat(5000), "上限");

    let dir = submission("evil-bot", |m| m);
    fs::write(
        dir.join("bot.wasm"),
        fs::read(bot("other", (0, 0), "")).unwrap(),
    )
    .unwrap();
    refused(&dir, "不符");
    let dir = submission("evil-bot", |m| m);
    fs::write(dir.join("bot.wasm"), vec![0; 1024 * 1024 + 1]).unwrap();
    refused(&dir, "上限");
    let dir = submission("evil-bot", |m| m);
    fs::write(dir.join("src/a b.rs"), "").unwrap();
    refused(&dir, "檔名只能");
    for (path, expected) in [
        ("src/.hidden", "檔名只能"),
        ("src/CLAUDE.md", "檔名只能"),
        ("notes.txt", "不需要"),
        (".gitattributes", "不需要"),
    ] {
        let dir = submission("evil-bot", |m| m);
        fs::write(dir.join(path), "").unwrap();
        refused(&dir, expected);
    }
    let dir = submission("evil-bot", |m| m);
    for i in 0..200 {
        fs::write(dir.join(format!("src/f{i}")), "").unwrap();
    }
    refused(&dir, "最多 200 個檔案");
}

/// 連結可以指到資料夾外面的任何檔案。
#[cfg(unix)]
#[test]
fn links_and_devices_are_refused() {
    use std::os::unix::fs::symlink;
    for file in ["manifest.toml", "bot.wasm", "src/lib.rs"] {
        let dir = submission("link-bot", |m| m);
        // 內容完全正確，也不能是連結。
        let outside = folder("outside").join("file");
        fs::rename(dir.join(file), &outside).unwrap();
        symlink(&outside, dir.join(file)).unwrap();
        refused(
            &dir,
            if file.starts_with("src") {
                "不可使用連結"
            } else {
                "不是一般檔案"
            },
        );
    }
    let dir = submission("link-bot", |m| m);
    fs::remove_dir_all(dir.join("src")).unwrap();
    symlink("/etc", dir.join("src")).unwrap();
    refused(&dir, "不是資料夾");

    let real = submission("real-bot", |m| m);
    let link = folder("submissions").join("linked-bot");
    let _ = fs::remove_file(&link);
    symlink(real, &link).unwrap();
    refused(&link.join(""), "不是資料夾");

    // 讀不完的裝置不能讓主程式用光記憶體。
    let out = wargame(&["check", "/dev/zero"]);
    assert!(text(&out.stderr).contains("不是一般檔案"));
}
