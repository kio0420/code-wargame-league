use game_wasm::Session;
use serde_json::{Value, json};

const RAIDER_STAFF: &[u8] =
    include_bytes!("../../../apps/web/samples/55b209707cb7404279e27d89017d3d77.cwr");

fn call(s: &mut Session, request: Value) -> Result<Value, String> {
    let mut reply: Value = serde_json::from_str(&s.call(request.to_string().as_bytes())).unwrap();
    match reply["error"].take() {
        Value::Null => Ok(reply["ok"].take()),
        error => Err(error.as_str().unwrap().into()),
    }
}

fn open(s: &mut Session, file: &[u8]) -> Result<Value, String> {
    let hex: String = file.iter().map(|b| format!("{b:02x}")).collect();
    let maps = json!([
        { "id": "valley", "map": include_str!("../../../maps/valley.txt") },
        { "id": "crossing", "map": include_str!("../../../maps/crossing.txt") },
    ]);
    call(s, json!({ "op": "open_replay", "file": hex, "maps": maps }))
}

fn frame(s: &mut Session, turn: usize, view: &str) -> Value {
    call(s, json!({ "op": "frame", "turn": turn, "view": view })).unwrap()
}

fn len(v: &Value) -> usize {
    v.as_array().unwrap().len()
}

#[test]
fn a_replay_can_be_read_in_any_order() {
    let mut s = Session::default();
    let info = open(&mut s, RAIDER_STAFF).unwrap();
    assert_eq!(info["map"], "crossing");
    assert_eq!(info["winner"], "blue");
    let last = len(&info["turns"]) - 1;
    let forward: Vec<Value> = (0..=last).map(|n| frame(&mut s, n, "all")).collect();
    for n in (0..=last).rev() {
        assert_eq!(frame(&mut s, n, "all"), forward[n]);
        assert_eq!(forward[n]["state"]["scores"], info["turns"][n]["scores"]);
    }
    assert!(
        call(
            &mut s,
            json!({ "op": "frame", "turn": last + 1, "view": "all" })
        )
        .is_err()
    );
}

/// 單方視角不能透露那一方看不到的事。
#[test]
fn one_sided_views_hide_what_that_side_cannot_see() {
    let mut s = Session::default();
    let last = len(&open(&mut s, RAIDER_STAFF).unwrap()["turns"]) - 1;
    let mut hidden = 0;
    for n in 0..=last {
        let all = frame(&mut s, n, "all");
        for (me, own, other, i) in [
            ("red", "units", "enemies", 0),
            ("blue", "enemies", "units", 1),
        ] {
            let view = frame(&mut s, n, me);
            assert_eq!(view["state"][own], all["state"][own], "己方單位完整顯示");
            let visible = view["state"]["visible"].as_array().unwrap();
            for enemy in view["state"][other].as_array().unwrap() {
                assert!(visible.contains(&enemy["at"]));
                assert!(enemy.get("cut").is_none(), "不透露敵軍的補給");
            }
            hidden += len(&all["state"][other]) - len(&view["state"][other]);
            assert_eq!(&view["overlays"]["sight"][i], &view["state"]["visible"]);
            assert_eq!(view["overlays"]["sight"][1 - i], json!([]));
            assert_eq!(view["state"]["supply"][1 - i], json!([]));
            for e in view["events"].as_array().unwrap() {
                let foe = e["unit"]["side"].as_str().is_some_and(|side| side != me);
                let private = [
                    "invalid",
                    "blocked",
                    "supply_lost",
                    "supply_restored",
                    "starved",
                ];
                assert!(
                    !(foe && private.contains(&e["type"].as_str().unwrap())),
                    "{e}"
                );
            }
        }
    }
    assert!(hidden > 50, "這場應該有很多看不到的單位");
}

#[test]
fn bad_replays_are_explained() {
    let mut s = Session::default();
    let mut fails = |file: &[u8], expected: &str| {
        let error = open(&mut s, file).unwrap_err();
        assert!(error.contains(expected), "{error}");
    };
    fails(b"", "這不是重播檔");
    fails(b"CWLR\x02", "較新的格式");
    fails(&RAIDER_STAFF[..500], "已損壞");
    let change = |at: usize| {
        let mut file = RAIDER_STAFF.to_vec();
        file[at] ^= 1;
        file
    };
    fails(&change(5), "規則版本 2");
    fails(&change(9), "找不到這份重播使用的地圖");
    // 換了種子，這場不會在同一回合結束。
    fails(&change(17), "內容已被更動");
    // 開局雜湊在雙方部署與回合數之後，位置見 docs/REPLAY.md。
    let blue = 28 + 3 * usize::from(RAIDER_STAFF[27]);
    let opening = blue + 1 + 3 * usize::from(RAIDER_STAFF[blue]) + 1;
    fails(&change(opening), "第 0 回合的雜湊不符");
    fails(&change(RAIDER_STAFF.len() - 1), "第 16 回合的雜湊不符");
}
