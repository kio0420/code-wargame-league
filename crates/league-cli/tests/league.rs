//! 每日比賽：執行、驗證，以及被竄改的結果。
mod common;

use std::{fs, path::Path};

use common::{Repo, result};
use serde_json::Value;

const DATE: &str = "2027-01-31";

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn play(repo: &Repo, out: &str) -> String {
    result(repo.wargame(&["league", "play", "--date", DATE, "--out", out])).unwrap()
}

fn verify(repo: &Repo, input: &str, site: &str, extra: &[&str]) -> Result<String, String> {
    let args = [
        "league", "verify", "--date", DATE, "--input", input, "--site", site,
    ];
    result(repo.wargame(&[&args, extra].concat()))
}

#[test]
fn a_day_is_played_verified_and_published() {
    let repo = Repo::new("league");
    repo.enter("alice", "north", "北風");
    // 合併時漏看的壞資料夾只會缺席，不影響其他人。
    repo.write("bots/broken/manifest.toml", b"format = 1");
    repo.commit();
    let out = play(&repo, "a");
    assert!(out.contains("broken 沒有出賽"), "{out}");
    assert!(out.contains("6 支指揮官，共 120 場"), "{out}");
    verify(&repo, "a", "site-a", &[]).unwrap();

    let day = json(&repo.0.join(format!("site-a/league/{DATE}.json")));
    let games = day["games"].as_array().unwrap();
    assert_eq!((games.len(), &day["void"]), (120, &Value::from(0)));
    assert_eq!(day["excluded"], serde_json::json!(["broken"]));
    assert_eq!(day["commit"], repo.git(&["rev-parse", "HEAD"]));
    let players = day["players"].as_array().unwrap();
    assert_eq!(players[0]["name"], "北風");
    assert_eq!(players[1]["id"], "builtin--recruit");
    let rankings = day["rankings"].as_array().unwrap();
    assert_eq!(rankings.len(), 3);
    for ranking in rankings {
        let rows = ranking["rows"].as_array().unwrap();
        let name = |r: &Value| players[r["player"].as_u64().unwrap() as usize]["name"].clone();
        // 在河谷，烏龜偶爾會贏過參謀。
        let strong = |r: &Value| name(r) == "參謀" || name(r) == "烏龜";
        assert!(rows[..2].iter().all(strong), "{rows:?}");
        // 北風和新兵是同一套策略，一定在最後兩名。
        assert!(rows[4..].iter().any(|r| name(r) == "北風"));
        let total = |r: &Value| {
            ["won", "drawn", "lost"]
                .iter()
                .map(|k| r[k].as_u64().unwrap())
                .sum::<u64>()
        };
        let expected = if ranking["map"] == "all" { 40 } else { 20 };
        assert!(rows.iter().all(|r| total(r) == expected));
    }
    let best = &games[day["best"].as_u64().unwrap() as usize];
    let replay = format!("site-a/replays/{}.cwr", best["replay"].as_str().unwrap());
    assert!(
        result(repo.wargame(&["replay", &replay]))
            .unwrap()
            .contains("驗證通過")
    );
    assert!(!day["awards"].as_array().unwrap().is_empty());

    // 相同的 commit 與日期重跑，結果逐位元相同。
    play(&repo, "b");
    verify(&repo, "b", "site-b", &[]).unwrap();
    let file = format!("league/{DATE}.json");
    let read = |site: &str| fs::read(repo.0.join(site).join(&file)).unwrap();
    assert_eq!(read("site-a"), read("site-b"));

    // 前幾天的結果會留在索引；其他賽季、檔名與日期不符的都略過。
    let mut old = day.clone();
    for (name, date, season) in [
        ("2027-01-30", "2027-01-30", 0),
        ("2027-01-29", "2027-01-29", 9),
        ("2027-01-28", "2027-01-01", 0),
    ] {
        (old["date"], old["season"]) = (date.into(), season.into());
        repo.write(&format!("past/{name}.json"), old.to_string().as_bytes());
    }
    repo.write("past/notes.txt", b"");
    verify(&repo, "a", "site-c", &["--past", "past"]).unwrap();
    let index = json(&repo.0.join("site-c/league/index.json"));
    let dates: Vec<_> = index["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["date"].clone())
        .collect();
    assert_eq!(dates, ["2027-01-30", DATE]);
    assert_eq!(index["days"][1]["rows"].as_array().unwrap().len(), 6);
}

/// 比賽環境就算完全被控制，也只能讓當天的結果作廢，不能改成績。
#[test]
fn tampered_results_are_refused() {
    let repo = Repo::new("tampered");
    play(&repo, "good");
    let replay = |n: usize| format!("bad/replays/{n}.cwr");
    let tamper = |change: &dyn Fn(&Repo), expected: &str| {
        let _ = fs::remove_dir_all(repo.0.join("bad"));
        fs::create_dir_all(repo.0.join("bad/replays")).unwrap();
        for file in fs::read_dir(repo.0.join("good/replays")).unwrap() {
            let file = file.unwrap();
            fs::copy(
                file.path(),
                repo.0.join("bad/replays").join(file.file_name()),
            )
            .unwrap();
        }
        fs::copy(
            repo.0.join("good/entrants.json"),
            repo.0.join("bad/entrants.json"),
        )
        .unwrap();
        change(&repo);
        let why = verify(&repo, "bad", "site", &[]).unwrap_err();
        assert!(why.contains(expected), "{expected}：{why}");
        assert!(!why.contains("panicked"), "{why}");
        assert!(!repo.0.join("site/league/index.json").exists());
    };
    let read = |repo: &Repo, n: usize| fs::read(repo.0.join(replay(n))).unwrap();
    // 換成另一場合法的重播。
    tamper(
        &|r| r.write(&replay(0), &read(r, 2)),
        "第 0 場的重播不可信：種子不符",
    );
    tamper(&|r| r.write(&replay(0), &read(r, 4)), "第 0 場的重播不可信");
    // 內容和狀態雜湊不符。
    tamper(
        &|r| {
            let mut file = read(r, 7);
            *file.last_mut().unwrap() ^= 1;
            r.write(&replay(7), &file);
        },
        "第 7 場的重播不可信",
    );
    tamper(&|r| r.write(&replay(3), &vec![0; 300 * 1024]), "上限");
    // 隱藏輸掉的場次。
    tamper(
        &|r| (0..5).for_each(|n| fs::remove_file(r.0.join(replay(n))).unwrap()),
        "作廢",
    );
    // 名單多一個人、少一個內建對手，或不是名單。
    let list = |r: &Repo| fs::read_to_string(r.0.join("bad/entrants.json")).unwrap();
    let edit = |r: &Repo, text: String| r.write("bad/entrants.json", text.as_bytes());
    tamper(&|r| edit(r, list(r).replace('[', "[\"ghost\",")), "名單");
    tamper(
        &|r| {
            edit(
                r,
                list(r).replace("\"builtin--staff\"", "\"builtin--charge\""),
            )
        },
        "名單",
    );
    tamper(&|r| edit(r, "{".into()), "名單");

    for date in ["today", "2027-1-31", "../../../x", "2027-01-3a"] {
        let args = ["league", "play", "--date", date, "--out", "x"];
        assert!(result(repo.wargame(&args)).unwrap_err().contains("--date"));
    }
    // 規則改版後，一定要開始新的賽季。
    let season = fs::read_to_string(repo.0.join("seasons/current.toml")).unwrap();
    repo.write(
        "seasons/current.toml",
        season.replace("engine = 2", "engine = 1").as_bytes(),
    );
    let args = ["league", "play", "--date", DATE, "--out", "x"];
    assert!(
        result(repo.wargame(&args))
            .unwrap_err()
            .contains("新的賽季")
    );
}
