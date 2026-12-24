//! 惡意指揮官：每一支都只能讓自己落敗，不能影響主程式、對手或其他場次。
mod common;
use std::time::{Duration, Instant};

use common::*;

use bot_host::*;
use game_core::*;

/// SPEC 第 10 節的惡意指揮官，加上自己想到的。都是紅方，而且必定落敗。
fn gallery() -> Vec<(&'static str, Bot)> {
    let turn = |turn: &str| Bot {
        turn: turn.into(),
        ..red()
    };
    let extra = |extra: &str| Bot {
        extra: extra.into(),
        ..red()
    };
    let endless = "(loop $l (br $l)) unreachable";
    let mut garbage = red();
    garbage.force = vec![0xff; 13];
    vec![
        ("無限迴圈", turn(endless)),
        (
            "在 init 無限迴圈",
            Bot {
                init: endless.into(),
                ..red()
            },
        ),
        (
            "無限要求記憶體",
            turn("(loop $l (drop (memory.grow (i32.const 1))) (br $l)) unreachable"),
        ),
        (
            "用完記憶體後亂寫",
            turn(
                "(local i32) (drop (memory.grow (i32.const 510)))
                 (loop $l
                    (i32.store (local.get 2) (i32.const -1))
                    (local.set 2 (i32.add (local.get 2) (i32.const 4096)))
                    (br $l)) unreachable",
            ),
        ),
        (
            "無限要求表格",
            Bot {
                turn: "(loop $l (drop (table.grow $t (ref.null func) (i32.const 1))) (br $l))
                    unreachable"
                    .into(),
                ..extra("(table $t 1 funcref)")
            },
        ),
        ("位址越界", turn("(i64.const 0x7fffffff_00000008)")),
        ("超大長度", turn("(i64.const -1)")),
        ("輸出亂碼", garbage),
        (
            "啟動時無限迴圈",
            extra(&format!("(func $s {endless}) (start $s)")),
        ),
        ("啟動時中止", extra("(func $s unreachable) (start $s)")),
        (
            "啟動時遞迴",
            extra("(func $s (call $s) (call $s)) (start $s)"),
        ),
        ("啟動資料越界", extra(r#"(data (i32.const -1) "abc")"#)),
        (
            "啟動元素越界",
            extra("(table 1 funcref) (func $f) (elem (i32.const 5) func $f)"),
        ),
        (
            "巨大堆疊框遞迴",
            extra(&format!(
                "(func $s (local {}) (call $s) (call $s)) (start $s)",
                "v128 ".repeat(30_000)
            )),
        ),
        (
            "呼叫空的表格",
            Bot {
                turn: "(call_indirect $t (i32.const 0)) (i64.const 0)".into(),
                ..extra("(table $t 1 funcref)")
            },
        ),
        (
            "竄改收到的輸入後回傳",
            turn(
                "(memory.fill (local.get 0) (i32.const 255) (local.get 1))
                 (i64.or (i64.shl (i64.extend_i32_u (local.get 0)) (i64.const 32))
                    (i64.extend_i32_u (local.get 1)))",
            ),
        ),
    ]
}

/// 正常的一場。任何惡意對局之後，它的完整紀錄都必須不變。
fn peaceful(sandbox: &Sandbox) -> String {
    let step = Order {
        unit: 0,
        command: Command::Move(vec![at(1, 1)]),
    };
    let bots = [Bot::new(at(0, 1), &[step]), blue()];
    let [r, b] = bots.map(|b| sandbox.load(&b.wasm()).unwrap());
    format!("{:?}", play(sandbox, &map(), [&r, &b], 3).unwrap())
}

#[test]
fn hostile_commanders_only_defeat_themselves() {
    let sandbox = Sandbox::new().unwrap();
    let expected = peaceful(&sandbox);
    let victim = sandbox.load(&blue().wasm()).unwrap();
    for (name, bot) in gallery() {
        let bot = sandbox.load(&bot.wasm()).expect(name);
        let mut records = (0..2).map(|_| {
            // 作廢重跑等於讓輸家賴帳，所以惡意行為絕不能被當成平台問題。
            play(&sandbox, &map(), [&bot, &victim], 7).unwrap_or_else(|e| panic!("{name}：{e:?}"))
        });
        let [first, second] = [(); 2].map(|_| records.next().unwrap());
        assert_eq!(first.winner, Some(Side::Blue), "{name}");
        assert!(first.forfeits[0].is_some(), "{name}");
        assert_eq!(first.forfeits[1], None, "{name}");
        assert_eq!(format!("{first:?}"), format!("{second:?}"), "{name}");
        assert_eq!(peaceful(&sandbox), expected, "{name} 影響了下一場");
    }
}

/// 同時進行的其他場次也不受影響。
#[test]
fn hostile_commanders_do_not_affect_parallel_matches() {
    let sandbox = Sandbox::new().unwrap();
    let expected = peaceful(&sandbox);
    let victim = sandbox.load(&blue().wasm()).unwrap();
    let hostile: Vec<_> = gallery()
        .into_iter()
        .map(|(_, bot)| sandbox.load(&bot.wasm()).unwrap())
        .collect();
    std::thread::scope(|s| {
        let attacks = [0, 1].map(|half| {
            let (sandbox, victim, hostile) = (&sandbox, &victim, &hostile);
            s.spawn(move || {
                for bot in hostile.iter().skip(half).step_by(2) {
                    play(sandbox, &map(), [bot, victim], 7).unwrap();
                }
            })
        });
        let mut games = 0;
        while games < 5 || attacks.iter().any(|a| !a.is_finished()) {
            assert_eq!(peaceful(&sandbox), expected);
            games += 1;
        }
    });
}

/// 需要呼叫 Wasmtime 內部函式的指令比一般指令慢數十倍，收費太低就能拖垮比賽。
#[test]
fn slow_instructions_cost_more() {
    let setup = r#"(table $t 1 funcref) (func $f) (elem $e func $f) (data $d "x")"#;
    let zeros = "(i32.const 0) ".repeat(3);
    let sandbox = Sandbox::new().unwrap();
    for (body, least) in [
        ("(drop (ref.func $f))".to_string(), 50),
        ("(drop (memory.grow (i32.const 0)))".into(), 100),
        (
            "(drop (table.grow $t (ref.null func) (i32.const 0)))".into(),
            100,
        ),
        ("(elem.drop $e)".into(), 50),
        (format!("(table.init $t $e {zeros})"), 20),
        (format!("(table.copy {zeros})"), 20),
        (
            "(table.fill $t (i32.const 0) (ref.null func) (i32.const 0))".into(),
            20,
        ),
        (format!("(memory.fill {zeros})"), 10),
        (format!("(memory.copy {zeros})"), 10),
        (format!("(memory.init $d {zeros})"), 10),
    ] {
        let bot = |turn: String| Bot {
            extra: setup.into(),
            turn,
            ..red()
        };
        let used = |bot: Bot| {
            let bot = sandbox.load(&bot.wasm()).unwrap();
            let mut instance = sandbox.start(&bot).unwrap();
            instance.turn(&[]).unwrap();
            TURN_FUEL - instance.fuel_left()
        };
        let cost = used(bot(format!("{body} (i64.const 0)"))) - used(bot("(i64.const 0)".into()));
        assert!(cost >= least, "{body} 只收 {cost}");

        // 用完一整回合的 fuel 也要遠低於 20 秒的緊急上限，否則輸家可以讓敗場作廢。
        let endless = bot(format!("(loop $l {} (br $l)) unreachable", body.repeat(50)));
        let endless = sandbox.load(&endless.wasm()).unwrap();
        let mut instance = sandbox.start(&endless).unwrap();
        let begun = Instant::now();
        assert_eq!(instance.turn(&[]), Err(Failure::OutOfFuel.into()));
        let took = begun.elapsed();
        assert!(took < Duration::from_secs(2), "{body} 花了 {took:?}");
    }
}

/// 讀取沒有快取的記憶體，或在大量函式之間跳躍，每個指令都要等主記憶體。
#[test]
fn waiting_for_memory_costs_more() {
    // 每一格存著下一格的位址，順序打亂，而且每次讀取都跨過兩個快取行。
    let memory = Bot {
        memory: "(memory (export \"memory\") 512)",
        extra: "(global $p (mut i32) (i32.const 131070))".into(),
        init: "(local $i i32) (loop $l
            (i32.store (i32.add (i32.const 131070) (i32.shl (local.get $i) (i32.const 6)))
              (i32.add (i32.const 131070) (i32.shl (i32.and (i32.add (i32.mul (local.get $i)
                (i32.const 1664525)) (i32.const 1013904223)) (i32.const 262143)) (i32.const 6))))
            (br_if $l (i32.lt_u (local.tee $i (i32.add (local.get $i) (i32.const 1)))
              (i32.const 262144)))) (i64.const 0)"
            .into(),
        turn: format!(
            "(loop $l (global.set $p (global.get $p) {}) (br $l)) unreachable",
            "(i32.load) ".repeat(1000)
        ),
        ..red()
    };
    let count = 32_768u64;
    let functions: String = (0..count)
        .map(|i| {
            format!(
                "(func (type $f) (i32.const {}))",
                (i * 1_664_525 + 1_013_904_223) % count
            )
        })
        .collect();
    let list: String = (0..count).map(|i| format!("{i} ")).collect();
    let calls = Bot {
        extra: format!(
            "(table {count} funcref) (elem (i32.const 0) func {list})
             (global $p (mut i32) (i32.const 0))"
        ),
        turn: format!(
            "(loop $l {} (br $l)) unreachable",
            "(global.set $p (call_indirect (type $f) (global.get $p)))".repeat(500)
        ),
        ..red()
    };
    // 型別與函式要放在最前面，編號才會從 0 開始。
    let calls = Bot {
        extra: format!("(type $f (func (result i32))) {functions} {}", calls.extra),
        ..calls
    };
    let sandbox = Sandbox::new().unwrap();
    for bot in [memory, calls] {
        let commander = sandbox.load(&bot.wasm()).unwrap();
        let mut instance = sandbox.start(&commander).unwrap();
        instance.init(&[]).unwrap();
        let begun = Instant::now();
        assert_eq!(instance.turn(&[]), Err(Failure::OutOfFuel.into()));
        let took = begun.elapsed();
        println!("一回合最久 {took:?}");
        // 部署的 fuel 是一回合的 5 倍，也要遠低於 20 秒的緊急上限。
        assert!(took < Duration::from_millis(2500), "花了 {took:?}");
    }
}

/// 錯誤訊息會引用檔案內容，不能讓它操控終端機或偽裝文字。
#[test]
fn error_messages_cannot_carry_control_characters() {
    let evil = r"\1b[2J\u{202e}<script>";
    let long = "A".repeat(100_000);
    let sandbox = Sandbox::new().unwrap();
    for text in [
        format!(r#"(module (import "{evil}" "{long}" (func)))"#),
        format!(r#"(module (func) (export "{evil}" (func 0)) (export "{evil}" (func 0)))"#),
    ] {
        let wasm = wat::parse_str(text).unwrap();
        let message = sandbox.load(&wasm).err().unwrap().to_string();
        assert!(message.contains("<script>"), "應該引用了名稱：{message}");
        assert!(
            !message.chars().any(|c| c.is_control() || is_hidden(c)),
            "{message:?}"
        );
        assert!(message.chars().count() < 400);
    }
}

/// 固定順序的亂數，失敗時可以重現。
fn random(state: &mut u64) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 16) as usize
}

/// 隨機改壞的檔案與輸出，只能被拒絕或正常判定，不能讓主程式當掉或讓比賽作廢。
#[test]
fn random_damage_never_breaks_the_host() {
    let sandbox = Sandbox::new().unwrap();
    let victim = sandbox.load(&blue().wasm()).unwrap();
    let mut state = 0x5eed;
    let orders = [
        Order {
            unit: 0,
            command: Command::Move(vec![at(1, 1), at(2, 1)]),
        },
        Order {
            unit: 1,
            command: Command::Attack(at(3, 1)),
        },
    ];
    let original = Bot::new(at(0, 1), &orders).wasm();
    let (mut refused, mut lost, mut played) = (0, 0, 0);
    for _ in 0..3000 {
        let mut wasm = original.clone();
        for _ in 0..=random(&mut state) % 3 {
            let at = 8 + random(&mut state) % (wasm.len() - 8);
            wasm[at] = random(&mut state) as u8;
        }
        match sandbox.load(&wasm) {
            Err(_) => refused += 1,
            Ok(bot) => {
                let record = play(&sandbox, &map(), [&bot, &victim], 7).unwrap();
                assert_eq!(record.forfeits[1], None);
                match record.forfeits[0] {
                    Some(_) => lost += 1,
                    None => played += 1,
                }
            }
        }
    }
    // 三種結果都要出現，測試才有意義。
    assert!(
        refused > 50 && lost > 50 && played > 50,
        "{refused} {lost} {played}"
    );
}
