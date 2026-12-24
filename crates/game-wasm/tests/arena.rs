//! 練兵場：由呼叫端轉交指揮官的輸入與輸出。
use builtin_bots::native;
use game_wasm::Session;
use serde_json::{Value, json};

const VALLEY: &str = include_str!("../../../maps/valley.txt");
const TURTLE_RAIDER: &[u8] =
    include_bytes!("../../../apps/web/samples/6cc51c9fbf6f57a4013a34cb3696441d.cwr");

fn call(s: &mut Session, request: Value) -> Result<Value, String> {
    let mut reply: Value = serde_json::from_str(&s.call(request.to_string().as_bytes())).unwrap();
    match reply["error"].take() {
        Value::Null => Ok(reply["ok"].take()),
        error => Err(error.as_str().unwrap().into()),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(v: &Value) -> Vec<u8> {
    let text = v.as_str().unwrap();
    let pairs = (0..text.len()).step_by(2);
    pairs
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// 練兵場和 CLI 使用相同的輸入，所以同樣的種子會存出一模一樣的重播檔。
#[test]
fn the_arena_plays_the_same_match_as_the_cli() {
    let mut s = Session::default();
    let mut bots = ["turtle", "raider"].map(|n| native(n).unwrap());
    let sides = ["red", "blue"];
    let forces = [0, 1].map(|i| {
        let request = json!({ "op": "init_input", "map": VALLEY, "seed": 1, "side": sides[i] });
        hex(&bots[i].init(&bytes(&call(&mut s, request).unwrap())))
    });
    let new =
        json!({ "op": "new", "map": VALLEY, "seed": 1, "force": forces[0], "enemy": forces[1] });
    let mut state = call(&mut s, new).unwrap()["state"].take();
    let error = call(&mut s, json!({ "op": "save_replay" })).unwrap_err();
    assert!(error.contains("還沒打完"), "{error}");
    while state["outcome"].is_null() {
        let orders = [0, 1].map(|i| {
            let request = json!({ "op": "turn_input", "side": sides[i] });
            hex(&bots[i].turn(&bytes(&call(&mut s, request).unwrap())))
        });
        let step = json!({ "op": "step", "orders": orders[0], "enemy": orders[1] });
        state = call(&mut s, step).unwrap()["state"].take();
    }
    let file = call(&mut s, json!({ "op": "save_replay" })).unwrap();
    assert_eq!(bytes(&file), TURTLE_RAIDER);
}

/// 指揮官的輸出不可信：壞掉的內容只會得到說明，對戰狀態不變。
#[test]
fn bad_output_is_blamed_on_the_right_side() {
    let mut s = Session::default();
    let request = json!({ "op": "init_input", "map": VALLEY, "seed": 1, "side": "blue" });
    let input = bytes(&call(&mut s, request).unwrap());
    let good = hex(&native("charge").unwrap().init(&input));
    let new = |force: &str, enemy: &str| json!({ "op": "new", "map": VALLEY, "seed": 1, "force": force, "enemy": enemy });
    let mut fails = |request: Value, expected: &str| {
        let error = call(&mut s, request).unwrap_err();
        assert!(error.contains(expected), "{error}");
    };
    fails(new(&good, &good), "紅軍的部署不合規則");
    fails(new("43", &good), "紅軍的程式送出格式錯誤的部署");
    let human = json!([{ "kind": "infantry", "at": [1, 6] }]);
    let new = |enemy: &str| json!({ "op": "new", "map": VALLEY, "seed": 1, "force": human, "enemy": enemy });
    fails(new("zz"), "十六進位");
    fails(new("43574c"), "藍軍的程式送出格式錯誤的部署");

    let before = call(&mut s, new(&good)).unwrap()["state"].take();
    for (enemy, expected) in [
        (json!(null), "缺少"),
        (json!("00"), "藍軍的程式送出格式錯誤的命令"),
    ] {
        let step = json!({ "op": "step", "orders": [], "enemy": enemy });
        assert!(call(&mut s, step).unwrap_err().contains(expected));
    }
    let input = call(&mut s, json!({ "op": "turn_input", "side": "red" })).unwrap();
    assert_eq!(bytes(&input)[4], 3);
    assert_eq!(before["turn"], 0);
}

#[test]
fn lessons_report_the_result() {
    let mut s = Session::default();
    let lesson = call(&mut s, json!({ "op": "lesson", "number": 3 })).unwrap();
    assert_eq!(lesson["turns"], 5);
    let wait = json!({ "op": "step", "orders": [] });
    for _ in 0..2 {
        assert_eq!(call(&mut s, wait.clone()).unwrap()["passed"], Value::Null);
    }
    let hit = |unit| json!({ "unit": unit, "type": "attack", "at": [4, 2] });
    let step = json!({ "op": "step", "orders": [hit(0), hit(1)] });
    assert_eq!(call(&mut s, step).unwrap()["passed"], true);
    assert!(call(&mut s, json!({ "op": "lesson", "number": 6 })).is_err());
}
