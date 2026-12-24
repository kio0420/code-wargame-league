use std::{fs, path::PathBuf, process::Command};

fn wargame(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_wargame"))
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(text).unwrap())
}

fn temp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// 網頁上的示範戰役必須能由目前的內建對手重現。規則或內建對手改變後，用
/// `UPDATE_SAMPLES=1 cargo test -p league-cli --test replay` 重新產生，
/// 再依照訊息更新 `apps/web/src/samples.ts` 的編號與說明。
#[test]
fn web_samples_are_reproducible() {
    let folder = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/web/samples"
    ));
    let list = fs::read_to_string(folder.join("../src/samples.ts")).unwrap();
    let update = std::env::var_os("UPDATE_SAMPLES").is_some();
    let mut ids = vec![];
    for (red, blue, map, seed) in [
        ("raider", "staff", "crossing", "2"),
        ("turtle", "raider", "valley", "1"),
        ("staff", "turtle", "crossing", "3"),
    ] {
        let path = temp(&format!("{red}-{blue}.cwr"));
        let file = path.to_str().unwrap();
        let bots = [format!("builtin:{red}"), format!("builtin:{blue}")];
        let map = format!("maps/{map}.txt");
        let (ok, text) = wargame(&[
            "run", &bots[0], &bots[1], "--map", &map, "--seed", seed, "--replay", file,
        ]);
        assert!(ok, "{text}");
        let id = text.split("重播編號：").nth(1).unwrap().trim().to_string();
        let sample = folder.join(format!("{id}.cwr"));
        if update {
            fs::copy(&path, &sample).unwrap();
            println!("{red} 對 {blue}：{id}");
        }
        assert_eq!(
            fs::read(&sample).ok(),
            fs::read(&path).ok(),
            "{red} 對 {blue}：{id}"
        );
        assert!(update || list.contains(&id), "samples.ts 缺少 {id}");
        let (ok, text) = wargame(&["replay", file]);
        assert!(ok && text.contains(&id), "{text}");
        ids.push(id);
    }
    assert_eq!(
        fs::read_dir(&folder).unwrap().count(),
        ids.len(),
        "有多餘的示範檔"
    );
}

#[test]
fn damaged_replays_are_refused() {
    let path = temp("damaged.cwr");
    let file = path.to_str().unwrap();
    let run = ["run", "builtin:charge", "builtin:raider", "--replay", file];
    assert!(wargame(&run).0);
    let good = fs::read(&path).unwrap();
    for (at, expected) in [
        (17, "雜湊不符"),
        (9, "地圖不符"),
        (5, "規則版本"),
        (0, "不是完整"),
    ] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        fs::write(&path, bad).unwrap();
        let (ok, text) = wargame(&["replay", file]);
        assert!(!ok && text.contains(expected), "{text}");
    }
}

#[test]
fn reports_and_diagnosis_are_printed() {
    let (ok, text) = wargame(&["run", "builtin:recruit", "builtin:raider", "--report"]);
    assert!(ok, "{text}");
    for part in [
        "戰報",
        "這是本場最大的優勢變化",
        "紅方診斷",
        "藍方診斷",
        "敗給：",
        "運算量：平均",
    ] {
        assert!(text.contains(part), "缺少 {part}：{text}");
    }
    let (ok, text) = wargame(&["diagnose", "builtin:recruit", "--seeds", "1"]);
    assert!(ok, "{text}");
    for part in [
        "共 20 場",
        "對進攻型對手：",
        "對防守型對手：",
        "陣亡地點：",
        "--map maps/",
    ] {
        assert!(text.contains(part), "缺少 {part}：{text}");
    }
    assert!(!wargame(&["diagnose", "builtin:recruit", "--seeds", "0"]).0);
}
