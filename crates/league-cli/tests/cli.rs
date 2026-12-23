use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{Duration, Instant},
};

use game_core::{Hex, Kind, Placement};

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
        text(&out.stderr).contains("編譯超過"),
        "{}",
        text(&out.stderr)
    );
    assert!(begun.elapsed() < Duration::from_secs(20));
}

#[test]
fn project_names_cannot_leave_the_bots_folder() {
    for name in ["../evil", "a/b", "a\\b", "..", "", "-x", "_builtin", "中文"] {
        for command in ["new", "build"] {
            let output = wargame(&[command, name]);
            assert!(!output.status.success(), "{command} {name}");
            assert!(text(&output.stderr).contains("不是有效的 GitHub 帳號"));
        }
    }
}
