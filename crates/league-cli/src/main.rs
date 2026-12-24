//! `wargame`：檢查指揮官、在本機對戰、查看二進位訊息。
mod diagnose;
mod json;
mod league;
mod parallel;
mod precheck;
mod project;
mod recording;
mod review;
mod submission;

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use bot_host::{
    Commander, INIT_FUEL, MAX_WASM_BYTES, MatchRecord, PlayError, Sandbox, TURN_FUEL, play,
};
use game_core::{Game, Map, Side};

const HELP: &str = "\
用法：
  wargame new <GitHub 帳號> [--lang rust|ts]
      在 bots/ 裡建立可以直接編譯的範本，預設是 Rust。

  wargame build <GitHub 帳號>
      編譯成 bot.wasm，並更新 manifest.toml 的雜湊。

  wargame check <bot.wasm 或資料夾>
      檢查指揮官能不能參賽。資料夾會一併檢查 manifest.toml 與原始碼，例如 bots/my-name。

  wargame run <紅方.wasm> <藍方.wasm> [--map 地圖檔] [--seed 數字] [--report] [--replay 檔案] [--json] [--dump 資料夾]

      讓兩個指揮官打一場。檔案也可以換成內建對手，例如 builtin:charge。
      --map   預設是內建的河谷地圖
      --seed  預設是 1，相同種子的結果必定相同
      --report 印出戰報，以及不合法命令、損失與運算量的診斷
      --replay 把重播存成檔案，可以在網頁上播放
      --json  輸出完整紀錄，包含每回合命令、fuel 與狀態雜湊
      --dump  把每回合送給指揮官的輸入與收到的命令存成檔案，供除錯使用

  wargame replay <檔案> [--map 地圖檔]
      重算重播並驗證內容沒有被更動，再印出戰報。

  wargame diagnose <bot.wasm> [--seeds 數字]
      和所有內建對手對戰，統計對進攻型與防守型的勝率、失誤與損失。
      --seeds 每張地圖用幾個種子，預設是 3

  wargame review --base <版本> --head <版本> --author <GitHub 帳號> [--maintainer]
      檢查一個參賽 PR：只更動自己的資料夾、檔案合格、名稱不重複，而且試賽時不會當掉。

  wargame roster [版本]
      檢查某個 git 版本裡的所有參賽者，預設是 HEAD。

  wargame league play --date <日期> --out <資料夾>
      執行目前版本所有參賽者的每日比賽，存下重播。

  wargame league verify --date <日期> --input <資料夾> --site <資料夾> [--past <資料夾>]
      由重播重算結果與排名，產生網站資料。不執行任何指揮官。

  wargame builtin
      列出內建對手。

  wargame decode <檔案>
      把一則二進位訊息轉成 JSON，例如 --dump 存下的檔案。
";

/// 不必編譯就能使用的對手，由 `bots/_builtin/build.sh` 產生。
const BUILTIN: [Builtin; 5] = [
    Builtin {
        name: "recruit",
        about: "新兵：隨機合法命令",
        style: "其他",
        wasm: include_bytes!("../../../bots/_builtin/wasm/recruit.wasm"),
    },
    Builtin {
        name: "charge",
        about: "衝鋒：全軍直取總部",
        style: "進攻型",
        wasm: include_bytes!("../../../bots/_builtin/wasm/charge.wasm"),
    },
    Builtin {
        name: "turtle",
        about: "烏龜：固守總部與附近城市",
        style: "防守型",
        wasm: include_bytes!("../../../bots/_builtin/wasm/turtle.wasm"),
    },
    Builtin {
        name: "raider",
        about: "斷糧：奪城並切斷補給",
        style: "進攻型",
        wasm: include_bytes!("../../../bots/_builtin/wasm/raider.wasm"),
    },
    Builtin {
        name: "staff",
        about: "參謀：影響力地圖加有限搜尋",
        style: "其他",
        wasm: include_bytes!("../../../bots/_builtin/wasm/staff.wasm"),
    },
];

struct Builtin {
    name: &'static str,
    about: &'static str,
    /// 診斷時用來分組，見 `diagnose::STYLES`。
    style: &'static str,
    wasm: &'static [u8],
}

impl Builtin {
    /// 顯示名稱，例如「新兵」。
    fn title(&self) -> &'static str {
        self.about.split('：').next().unwrap_or(self.name)
    }
}

const VALLEY: &str = include_str!("../../../maps/valley.txt");
const CROSSING: &str = include_str!("../../../maps/crossing.txt");

fn main() -> ExitCode {
    // 指揮官與主程式共用堆疊；Windows 主執行緒的堆疊較小，改在足夠大的執行緒執行。
    let worker = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| run(std::env::args().skip(1).collect()));
    match worker.map(|w| w.join()) {
        Ok(Ok(Ok(()))) => ExitCode::SUCCESS,
        Ok(Ok(Err(why))) => {
            eprintln!("錯誤：{why}");
            ExitCode::FAILURE
        }
        _ => ExitCode::FAILURE,
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["new", name] => project::create(name, "rust"),
        ["new", name, "--lang", language] => project::create(name, language),
        ["build", name] => project::build(name),
        ["check", path] if Path::new(path).is_dir() => {
            let (size, _) = submission::check(Path::new(path))?;
            println!("檢查通過：{size} 位元組");
            Ok(())
        }
        ["check", path] => {
            let wasm = read(path)?;
            precheck::check(path)?;
            println!("檢查通過：{} 位元組", wasm.len());
            Ok(())
        }
        // 由 `precheck` 在獨立程序裡呼叫。
        [precheck::WORKER, path] => precheck::worker(&read(path)?),
        ["decode", path] => {
            let value = json::message(&read(path)?)?;
            println!("{}", json::pretty(&value));
            Ok(())
        }
        ["replay", path] => recording::check(path, None),
        ["replay", path, "--map", map] => recording::check(path, Some(map)),
        ["diagnose", path] => diagnose::many(path, path, 3).map(|_| ()),
        ["diagnose", path, "--seeds", n] => {
            let seeds = n.parse().map_err(|_| "--seeds 必須是整數")?;
            diagnose::many(path, path, seeds).map(|_| ())
        }
        [
            "review",
            "--base",
            base,
            "--head",
            head,
            "--author",
            author,
            ref rest @ ..,
        ] if matches!(rest, [] | ["--maintainer"]) => review::pull_request(&review::Options {
            base,
            head,
            author,
            maintainer: !rest.is_empty(),
        }),
        ["league", "play", "--date", date, "--out", out] => league::play(date, Path::new(out)),
        [
            "league",
            "verify",
            "--date",
            date,
            "--input",
            input,
            "--site",
            site,
            ref rest @ ..,
        ] if matches!(rest, [] | ["--past", _]) => {
            let past = rest.get(1).map(Path::new);
            league::verify(date, Path::new(input), Path::new(site), past)
        }
        ["roster"] => review::roster("HEAD"),
        ["roster", revision] => review::roster(revision),
        ["builtin"] => {
            for b in &BUILTIN {
                println!("builtin:{:8} {}", b.name, b.about);
            }
            Ok(())
        }
        ["run", ref rest @ ..] => fight(&Options::parse(rest)?),
        [] | ["help" | "--help" | "-h"] => {
            print!("{HELP}");
            Ok(())
        }
        _ => Err(format!("看不懂的指令\n\n{HELP}")),
    }
}

struct Options<'a> {
    bots: [&'a str; 2],
    map: Option<&'a str>,
    seed: u64,
    json: bool,
    report: bool,
    dump: Option<PathBuf>,
    replay: Option<PathBuf>,
}

impl<'a> Options<'a> {
    fn parse(args: &[&'a str]) -> Result<Self, String> {
        let mut bots = vec![];
        let (mut map, mut seed, mut json, mut report) = (None, 1, false, false);
        let (mut dump, mut replay) = (None, None);
        let mut args = args.iter();
        while let Some(&arg) = args.next() {
            let mut value = || args.next().copied().ok_or(format!("{arg} 後面缺少內容"));
            match arg {
                "--map" => map = Some(value()?),
                "--seed" => {
                    seed = value()?
                        .parse()
                        .map_err(|_| "--seed 必須是 0 以上的整數".to_string())?;
                }
                "--dump" => dump = Some(value()?.into()),
                "--replay" => replay = Some(value()?.into()),
                "--json" => json = true,
                "--report" => report = true,
                _ if arg.starts_with('-') => return Err(format!("沒有 {arg} 這個選項")),
                _ => bots.push(arg),
            }
        }
        if json && report {
            return Err("--json 與 --report 只能選一個".into());
        }
        let bots = bots
            .try_into()
            .map_err(|_| "需要剛好兩個指揮官檔案".to_string())?;
        Ok(Options {
            bots,
            map,
            seed,
            json,
            report,
            dump,
            replay,
        })
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    submission::read(Path::new(path), MAX_WASM_BYTES)
}

fn read_map(path: &str) -> Result<Map, String> {
    let text = String::from_utf8(read(path)?).map_err(|_| "地圖檔不是 UTF-8 文字")?;
    Map::parse(&text).map_err(|e| format!("地圖檔有誤：{e:?}"))
}

fn load(sandbox: &Sandbox, path: &str) -> Result<Commander, String> {
    let wasm = match path.strip_prefix("builtin:") {
        Some(name) => BUILTIN
            .iter()
            .find(|b| b.name == name)
            .ok_or(format!("沒有內建對手 {name}，請用 wargame builtin 查看"))?
            .wasm
            .to_vec(),
        None => {
            precheck::check(path)?;
            read(path)?
        }
    };
    sandbox.load(&wasm).map_err(|e| format!("{path}：{e}"))
}

fn play_error(e: PlayError) -> String {
    match e {
        PlayError::BadMap => "這張地圖的雙方部署區重疊，不能用於程式對戰".into(),
        PlayError::Infra(why) => format!("這場作廢，請重跑：{}", why.0),
    }
}

fn fight(options: &Options) -> Result<(), String> {
    let map = match options.map {
        Some(path) => read_map(path)?,
        None => Map::parse(VALLEY).map_err(|e| format!("內建地圖有誤：{e:?}"))?,
    };
    let sandbox = Sandbox::new().map_err(|e| e.0)?;
    let [red, blue] = options.bots;
    let (red, blue) = (load(&sandbox, red)?, load(&sandbox, blue)?);
    let record = play(&sandbox, &map, [&red, &blue], options.seed).map_err(play_error)?;
    if let Some(folder) = &options.dump {
        dump(folder, &map, &record)?;
    }
    let saved = match &options.replay {
        Some(path) => Some(recording::save(path, &map, &record)?),
        None => None,
    };
    if options.json {
        println!("{}", json::pretty(&json::record(&record)));
    } else {
        summary(&record);
        if let Some(id) = saved {
            println!("重播編號：{id}");
        }
        if options.report {
            diagnose::one(&map, &record)?;
        }
    }
    Ok(())
}

fn summary(record: &MatchRecord) {
    let name = |side: Side| ["紅方", "藍方"][side.index()];
    let how = match record.outcome {
        Some(game_core::Outcome::Headquarters(_)) => "占領總部",
        Some(_) => "比分數",
        None => "對手失敗",
    };
    match record.winner {
        Some(side) => println!("{}獲勝（{how}）", name(side)),
        None => println!("平手"),
    }
    println!("回合：{}", record.turns.len());
    println!("分數：紅 {}，藍 {}", record.scores[0], record.scores[1]);
    for side in Side::ALL {
        let i = side.index();
        if let Some(f) = &record.forfeits[i] {
            let when = match f.turn {
                0 => "部署時".to_string(),
                n => format!("第 {n} 回合"),
            };
            println!("{}在{when}失敗：{}", name(side), f.failure);
        }
        let most = record.turns.iter().map(|t| t.fuel[i]).max().unwrap_or(0);
        println!(
            "{}運算量：部署 {}/{INIT_FUEL}，單回合最多 {most}/{TURN_FUEL}",
            name(side),
            record.init_fuel[i],
        );
    }
}

/// 對戰可以完全重現，所以事後重算就能得到指揮官每回合收到的輸入。
fn dump(folder: &std::path::Path, map: &Map, record: &MatchRecord) -> Result<(), String> {
    let write = |name: String, bytes: Vec<u8>| {
        let path = folder.join(name);
        fs::write(&path, bytes).map_err(|e| format!("無法寫入 {}：{e}", path.display()))
    };
    fs::create_dir_all(folder).map_err(|e| format!("無法建立資料夾：{e}"))?;
    let name = |side: Side| ["red", "blue"][side.index()];
    for side in Side::ALL {
        let input = bot_host::init_input(map, record.seed, side);
        write(format!("000-{}-input.bin", name(side)), input)?;
    }
    if record.forces.iter().all(Vec::is_empty) {
        return Ok(());
    }
    let [red, blue] = &record.forces;
    let mut game =
        Game::new(map.clone(), [red, blue], record.seed).map_err(|e| format!("{e:?}"))?;
    for side in Side::ALL {
        let force = bot_abi::encode_force(&record.forces[side.index()]);
        write(format!("000-{}-output.bin", name(side)), force)?;
    }
    while game.outcome().is_none() {
        let n = game.turns_played() + 1;
        for side in Side::ALL {
            let input = bot_host::turn_input(&game, record.seed, side);
            write(format!("{n:03}-{}-input.bin", name(side)), input)?;
        }
        // 有一方失敗時，只留下失敗那回合的輸入。
        let Some(turn) = record.turns.get(n as usize - 1) else {
            break;
        };
        for side in Side::ALL {
            let orders = bot_abi::encode_orders(&turn.orders[side.index()]);
            write(format!("{n:03}-{}-output.bin", name(side)), orders)?;
        }
        let [red, blue] = &turn.orders;
        game.step([red, blue]).map_err(|e| format!("{e:?}"))?;
    }
    Ok(())
}
