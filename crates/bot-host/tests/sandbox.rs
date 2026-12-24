//! 每一種惡意或錯誤的行為，都只能讓該指揮官失敗。
mod common;
use std::time::Duration;

use common::*;

use bot_abi::DecodeError;
use bot_host::*;
use game_core::*;

const LOOP: &str = "(loop $l (br $l)) unreachable";

fn load_error(wat: &str) -> Failure {
    let wasm = wat::parse_str(wat).unwrap();
    Sandbox::new().unwrap().load(&wasm).err().expect("應該拒絕")
}

#[test]
fn endless_loops_run_out_of_fuel() {
    let endless = |f: fn(&mut Bot)| {
        let mut bot = red();
        f(&mut bot);
        bot
    };
    red_fails(&endless(|b| b.turn = LOOP.into()), 1, Failure::OutOfFuel);
    red_fails(&endless(|b| b.init = LOOP.into()), 0, Failure::OutOfFuel);
    red_fails(&endless(|b| b.alloc = LOOP.into()), 0, Failure::OutOfFuel);
    let start = endless(|b| b.extra = format!("(func $s {LOOP}) (start $s)"));
    red_fails(&start, 0, Failure::OutOfFuel);
}

/// 單一指令也能搬動大量記憶體，必須依資料量收費。
#[test]
fn bulk_memory_is_charged_by_size() {
    let turn = "(loop $l
        (memory.fill (i32.const 65536) (i32.const 1) (i32.const 65536))
        (br $l)) unreachable";
    let bot = Bot {
        turn: turn.into(),
        ..red()
    };
    let sandbox = Sandbox::new().unwrap();
    let mut instance = sandbox.start(&sandbox.load(&bot.wasm()).unwrap()).unwrap();
    let begun = std::time::Instant::now();
    assert_eq!(instance.turn(&[]), Err(Failure::OutOfFuel.into()));
    assert!(begun.elapsed() < Duration::from_secs(2), "收費過低");
}

/// 相同的程式與輸入，必定在相同的地方停止。
#[test]
fn fuel_use_is_reproducible() {
    let turn = "(local i32) (loop $l
        (i32.store (i32.const 0) (local.tee 2 (i32.add (local.get 2) (i32.const 1))))
        (br $l)) unreachable";
    let bot = Bot {
        turn: turn.into(),
        ..red()
    };
    let stopped_at = || {
        let sandbox = Sandbox::new().unwrap();
        let mut instance = sandbox.start(&sandbox.load(&bot.wasm()).unwrap()).unwrap();
        assert_eq!(instance.turn(&[]), Err(Failure::OutOfFuel.into()));
        instance.peek(0..4)
    };
    let first = stopped_at();
    assert_ne!(first, [0; 4]);
    assert!((0..5).all(|_| stopped_at() == first));
}

#[test]
fn memory_cannot_exceed_the_limit() {
    // 一直要求到失敗為止，再把得到的頁數當成錯誤的輸出長度回報。
    let turn = "(loop $l (br_if $l (i32.ne (memory.grow (i32.const 1)) (i32.const -1))))
        (i64.extend_i32_u (i32.add (i32.const 100000) (memory.size)))";
    let bot = Bot {
        turn: turn.into(),
        ..red()
    };
    let pages = (MAX_MEMORY / 65536) as u32;
    red_fails(&bot, 1, Failure::OutputTooLarge(100_000 + pages));

    let exact = Bot {
        memory: r#"(memory (export "memory") 512)"#,
        ..red()
    };
    assert_eq!(fight([&exact, &blue()]).unwrap().forfeits, [None, None]);
    let above = Bot {
        memory: r#"(memory (export "memory") 513)"#,
        ..red()
    };
    let result = Sandbox::new().unwrap().load(&above.wasm()).err();
    assert_eq!(result, Some(Failure::TooMuchMemory));
}

#[test]
fn tables_cannot_exceed_the_limit() {
    let bot = |extra: String| Bot { extra, ..red() };
    // 每個都在上限內，合計超過。
    let split = "(table 60000 funcref)".repeat(2);
    red_fails(&bot(split), 0, Failure::TooManyTables);
    red_fails(
        &bot("(table 4000000000 funcref)".into()),
        0,
        Failure::TooManyTables,
    );
    let many = bot("(table 0 funcref)".repeat(17));
    let result = Sandbox::new().unwrap().load(&many.wasm()).err();
    assert_eq!(result, Some(Failure::TooManyTables));

    let grow = Bot {
        turn: "(drop (table.grow $t (ref.null func) (i32.const 99999)))
            (i64.extend_i32_u (i32.add (i32.const 100000)
                (table.grow $t (ref.null func) (i32.const 1000))))"
            .into(),
        ..bot("(table $t 1 funcref)".into())
    };
    red_fails(&grow, 1, Failure::OutputTooLarge(99_999));
}

#[test]
fn returned_addresses_are_not_trusted() {
    let bot = |turn: &str| Bot {
        turn: turn.into(),
        ..red()
    };
    let cases = [
        // 位址在記憶體外、跨越結尾、相加後溢位、長度過大、全部為 1。
        (
            "(i64.const 0x7fffffff_00000008)",
            Failure::OutputOutOfBounds,
        ),
        (
            "(i64.const 0x0001fffc_00000008)",
            Failure::OutputOutOfBounds,
        ),
        (
            "(i64.const 0xffffffff_00004000)",
            Failure::OutputOutOfBounds,
        ),
        (
            "(i64.const 0x00000000_00004001)",
            Failure::OutputTooLarge(16385),
        ),
        ("(i64.const -1)", Failure::OutputTooLarge(u32::MAX)),
        ("(i64.const 0)", Failure::BadOutput(DecodeError::Truncated)),
    ];
    for (turn, failure) in cases {
        red_fails(&bot(turn), 1, failure);
    }
    for at in ["-1", "-8", "131071", "2147483647"] {
        let bad = Bot {
            alloc: format!("(i32.const {at})"),
            ..red()
        };
        red_fails(&bad, 0, Failure::BadAllocation);
    }
}

#[test]
fn bad_output_formats_lose_the_match() {
    let bad = |orders: &[u8]| {
        let mut bot = red();
        bot.turn = format!(
            "(i64.const {})",
            ((ORDERS_AT as u64) << 32) | orders.len() as u64
        );
        bot.orders = orders.to_vec();
        bot
    };
    let fails = |orders: &[u8], why| red_fails(&bad(orders), 1, Failure::BadOutput(why));
    fails(b"garbage!", DecodeError::BadMagic);
    fails(b"CWL\x02\x04\0\0\0\0\0", DecodeError::UnsupportedVersion(2));
    fails(b"CWL\x01\x04\0\0\0\xff\xff", DecodeError::Truncated);
    fails(b"CWL\x01\x04\0\0\0\0\0!", DecodeError::TrailingBytes);

    let mut nowhere = red();
    nowhere.force = b"CWL\x01\x02\0\0\0\x01\0\0\xff\xff".to_vec();
    let failed = fight([&nowhere, &blue()]).unwrap().forfeits;
    let reason = &failed[0].as_ref().unwrap().failure;
    assert!(matches!(reason, Failure::BadDeployment(_)), "{reason:?}");
}

/// 格式正確但不合法或重複的命令只視為待命，不會落敗。
#[test]
fn illegal_and_duplicate_orders_only_hold() {
    let order = |unit, command| Order { unit, command };
    let orders = [
        order(0, Command::Move(vec![at(1, 1)])),
        order(0, Command::Move(vec![at(0, 0)])),
        order(500, Command::Fortify),
    ];
    let record = fight([&Bot::new(at(0, 1), &orders), &blue()]).unwrap();
    assert_eq!(record.forfeits, [None, None]);
    let invalid = |e: &&Event| matches!(e, Event::InvalidOrder { .. });
    assert!(
        record
            .turns
            .iter()
            .all(|t| t.events.iter().filter(invalid).count() >= 2)
    );
}

#[test]
fn crashes_lose_the_match() {
    let bot = |extra: &str, turn: &str| Bot {
        extra: extra.into(),
        turn: turn.into(),
        ..red()
    };
    let recurse = bot("(func $f (call $f) (call $f))", "(call $f) (i64.const 0)");
    red_fails(&recurse, 1, Failure::StackOverflow);
    let divide = "(i64.div_u (i64.const 1) (i64.const 0))";
    let load = "(i64.load (i32.const -1))";
    for turn in ["unreachable", divide, load] {
        let record = fight([&bot("", turn), &blue()]).unwrap();
        let failure = &record.forfeits[0].as_ref().unwrap().failure;
        assert!(
            matches!(failure, Failure::Crashed(_)),
            "{turn}: {failure:?}"
        );
    }
}

#[test]
fn modules_must_match_the_interface() {
    use Failure::*;
    let whole = |s: &str| format!(r#"(module (memory (export "memory") 1) {s})"#);
    let import = r#"(module (import "wasi_snapshot_preview1" "fd_write" (func)))"#;
    let name = "wasi_snapshot_preview1.fd_write".to_string();
    assert_eq!(load_error(import), ImportsNotAllowed(name));
    let shared = r#"(module (import "env" "memory" (memory 1)))"#;
    assert_eq!(load_error(shared), ImportsNotAllowed("env.memory".into()));
    assert_eq!(load_error("(module)"), MissingExport("memory"));
    assert_eq!(load_error(&whole("")), MissingExport("alloc"));
    let wrong = r#"(func (export "alloc") (param i64) (result i32) i32.const 0)"#;
    assert_eq!(load_error(&whole(wrong)), WrongExportType("alloc"));
    let global = r#"(module (global (export "memory") i32 (i32.const 0)))"#;
    assert_eq!(load_error(global), WrongExportType("memory"));

    let sandbox = Sandbox::new().unwrap();
    let big = vec![0; MAX_WASM_BYTES + 1];
    assert_eq!(sandbox.load(&big).err(), Some(FileTooLarge(big.len())));
    // 只接受二進位檔，不接受文字格式。
    for bytes in [&b""[..], b"\0asm", b"(module)", &[0xff; 100]] {
        assert!(matches!(sandbox.load(bytes), Err(InvalidModule(_))));
    }
}

#[test]
fn features_that_break_determinism_are_off() {
    let bodies = [
        ("執行緒", "(memory 1 1 shared)"),
        ("第二個記憶體", "(memory 1)"),
        ("64 位元記憶體", "(memory i64 1)"),
        (
            "relaxed SIMD",
            "(func (param v128 v128) (result v128)
                (i8x16.relaxed_swizzle (local.get 0) (local.get 1)))",
        ),
        ("例外", "(tag)"),
        ("GC", "(type (struct (field i32)))"),
        ("尾端呼叫", "(func $f (return_call $f))"),
    ];
    for (name, extra) in bodies {
        let bot = Bot {
            extra: extra.into(),
            memory: if extra.starts_with("(memory") && name != "第二個記憶體" {
                ""
            } else {
                red().memory
            },
            ..red()
        };
        let result = Sandbox::new().unwrap().load(&bot.wasm()).err();
        assert!(
            matches!(result, Some(Failure::InvalidModule(_))),
            "{name}: {result:?}"
        );
    }
}

/// 不同處理器算出的 NaN 位元可能不同，必須統一。
#[test]
fn nan_bits_are_canonical() {
    let turn = "(i32.store (i32.const 0) (i32.reinterpret_f32
        (f32.add (f32.reinterpret_i32 (i32.const 0xffa12345)) (f32.const 1))))
        (i64.const 0)";
    let bot = Bot {
        turn: turn.into(),
        ..red()
    };
    let sandbox = Sandbox::new().unwrap();
    let mut instance = sandbox.start(&sandbox.load(&bot.wasm()).unwrap()).unwrap();
    instance.turn(&[]).unwrap();
    assert_eq!(instance.peek(0..4), 0x7fc0_0000u32.to_le_bytes());
}

/// 實際時間超過上限是機器的問題，不能判指揮官落敗。
#[test]
fn running_out_of_time_is_not_a_loss() {
    let sandbox = Sandbox::with_wall_limit(Duration::ZERO).unwrap();
    // 除法每次只收 1 fuel 卻很慢，用完 1 億 fuel 前一定會先超過時間。
    let divide = "(local.set 2 (i64.div_u (i64.const -1) (i64.or (local.get 2) (i64.const 1))))";
    let bot = Bot {
        init: format!(
            "(local i64) (loop $l {} (br $l)) unreachable",
            divide.repeat(50)
        ),
        ..red()
    };
    let [r, b] = [&bot, &blue()].map(|b| sandbox.load(&b.wasm()).unwrap());
    let result = play(&sandbox, &map(), [&r, &b], 1);
    assert!(matches!(result, Err(PlayError::Infra(_))), "{result:?}");
    // 但要知道是誰造成的，才能處理一再發生的人。
    assert_eq!((r.timeouts(), b.timeouts()), (1, 0));
    assert!(!r.time_spent().is_zero());
}
