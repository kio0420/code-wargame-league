mod common;
use common::*;

use bot_host::*;
use game_core::*;

#[test]
fn an_idle_match_runs_to_the_turn_limit() {
    let record = fight([&red(), &blue()]).unwrap();
    assert_eq!(record.turns.len(), MAX_TURNS as usize);
    assert_eq!(record.outcome, Some(Outcome::Draw));
    assert_eq!((record.winner, record.forfeits), (None, [None, None]));
    assert!(record.init_fuel.iter().all(|&f| f > 0 && f < INIT_FUEL));
    // 固定的數字，確保 Linux 與 Windows 的計量相同。升級 Wasmtime 後可能改變。
    assert!(
        record.turns.iter().all(|t| t.fuel == [4, 4]),
        "{:?}",
        record.turns[0].fuel
    );
}

/// 紅方一路走到藍方總部並守住，過程只靠指揮官送出的位元組。
/// 每回合送出整條路上的命令，走不到的部分由規則引擎判為不合法。
#[test]
fn commands_from_the_sandbox_reach_the_engine() {
    let turn = format!(
        "(local $n i32)
         (local.set $n (i32.load16_u offset=8 (local.get 0)))
         ;; 第 n 回合移動到第 n 欄
         (i32.store8 (i32.const {}) (local.get $n))
         {}",
        ORDERS_AT + 14,
        // 走到藍方總部後改為待命（送出空的命令清單）。
        "(if (result i64) (i32.gt_u (local.get $n) (i32.const 8))
            (then (i64.const 0x0000_0c00_0000_000a))
            (else (i64.const 0x0000_0800_0000_0010)))"
    );
    let step = Order {
        unit: 0,
        command: Command::Move(vec![at(0, 1)]),
    };
    let red = Bot {
        turn,
        extra: r#"(data (i32.const 3072) "CWL\01\04\00\00\00\00\00")"#.into(),
        ..Bot::new(at(0, 1), &[step])
    };
    let record = fight([&red, &Bot::new(at(8, 0), &[])]).unwrap();
    assert_eq!(record.forfeits, [None, None]);
    assert_eq!(record.outcome, Some(Outcome::Headquarters(Side::Red)));
    assert_eq!(record.turns.len(), 9);
}

#[test]
fn replaying_the_recorded_orders_gives_the_same_states() {
    let attack = |unit, pos| Order {
        unit,
        command: Command::Move(vec![pos]),
    };
    let bots = [
        Bot::new(at(0, 1), &[attack(0, at(1, 1)), attack(9, at(1, 1))]),
        blue(),
    ];
    let first = fight([&bots[0], &bots[1]]).unwrap();
    let second = fight([&bots[0], &bots[1]]).unwrap();
    assert_eq!(format!("{first:?}"), format!("{second:?}"));

    let [r, b] = &first.forces;
    let mut game = Game::new(map(), [r, b], first.seed).unwrap();
    for turn in &first.turns {
        let events = game.step([&turn.orders[0], &turn.orders[1]]).unwrap();
        assert_eq!(
            (events, game.state_hash()),
            (turn.events.clone(), turn.state_hash)
        );
    }
    assert_eq!(
        (game.outcome(), game.scores()),
        (first.outcome, first.scores)
    );
}

/// 記憶體在同一場內保留，換一場就重置。
#[test]
fn memory_lasts_for_one_match_only() {
    // 第 3 次呼叫 turn 時中止。如果記憶體跨場保留，第二場會更早中止。
    let red = Bot {
        extra: "(global $calls (mut i32) (i32.const 0))".into(),
        turn: format!(
            "(i32.store (i32.const 0) (i32.add (i32.load (i32.const 0)) (i32.const 1)))
             (global.set $calls (i32.add (global.get $calls) (i32.const 1)))
             (if (i32.eq (i32.const 6) (i32.add (i32.load (i32.const 0)) (global.get $calls)))
                (then unreachable))
             {}",
            Bot::default().turn
        ),
        ..red()
    };
    let sandbox = Sandbox::new().unwrap();
    let [r, b] = [&red, &blue()].map(|b| sandbox.load(&b.wasm()).unwrap());
    for _ in 0..2 {
        let record = play(&sandbox, &map(), [&r, &b], 7).unwrap();
        assert_eq!(record.forfeits[0].as_ref().unwrap().turn, 3);
    }
}

#[test]
fn both_sides_failing_together_is_a_draw() {
    let broken = |b: Bot| Bot {
        turn: "unreachable".into(),
        ..b
    };
    let record = fight([&broken(red()), &broken(blue())]).unwrap();
    assert!(
        record
            .forfeits
            .iter()
            .all(|f| f.as_ref().unwrap().turn == 1)
    );
    assert_eq!((record.winner, record.outcome), (None, None));
    // 雙方部署都不合法時，也不能只怪先檢查的一方。
    let record = fight([&blue(), &red()]).unwrap();
    assert!(
        record
            .forfeits
            .iter()
            .all(|f| f.as_ref().unwrap().turn == 0)
    );
    assert_eq!(record.winner, None);
}

#[test]
fn overlapping_deploy_zones_are_refused() {
    let map = Map::parse("R . . . . . B").unwrap();
    let sandbox = Sandbox::new().unwrap();
    let bot = sandbox.load(&red().wasm()).unwrap();
    let result = play(&sandbox, &map, [&bot, &bot], 1);
    assert_eq!(result.unwrap_err(), PlayError::BadMap);
}

/// 效能參考：雙方每回合都用掉約 1,900 萬 fuel。執行方式：
/// `cargo test -p bot-host --test play -- --ignored --nocapture`
#[test]
#[ignore = "只供量測"]
fn time_a_match_at_full_fuel() {
    let work = "(local i32 i32) (loop $l
        (i32.store (i32.and (local.get 3) (i32.const 65532)) (i32.add (local.get 3) (i32.const 16)))
        (local.set 3 (i32.add (i32.mul (local.get 3) (i32.const 1103515245)) (i32.const 12345)))
        (local.set 2 (i32.add (local.get 2) (i32.const 1)))
        (br_if $l (i32.lt_u (local.get 2) (i32.const 850000))))";
    let busy = |b: Bot| Bot {
        turn: format!("{work} (i64.const 0x20000_0000000a)"),
        memory: r#"(memory (export "memory") 3)"#,
        extra: r#"(data (i32.const 131072) "CWL\01\04\00\00\00\00\00")"#.into(),
        ..b
    };
    let begun = std::time::Instant::now();
    let record = fight([&busy(red()), &busy(blue())]).unwrap();
    assert_eq!(record.forfeits, [None, None]);
    println!(
        "{:?}，每回合 {} fuel",
        begun.elapsed(),
        record.turns[0].fuel[0]
    );
}
