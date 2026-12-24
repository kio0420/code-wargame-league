use game_wasm::Session;
use serde_json::{Value, json};

const VALLEY: &str = include_str!("../../../maps/valley.txt");
const CROSSING: &str = include_str!("../../../maps/crossing.txt");

fn ok(s: &mut Session, request: Value) -> Value {
    let mut reply: Value = serde_json::from_str(&s.call(request.to_string().as_bytes())).unwrap();
    assert!(reply.get("error").is_none(), "{reply}");
    reply["ok"].take()
}

fn start(s: &mut Session, seed: u32) -> Value {
    let map = ok(s, json!({ "op": "map", "map": VALLEY }));
    ok(
        s,
        json!({ "op": "new", "map": VALLEY, "force": map["suggested"], "seed": seed }),
    )
}

/// 同一份紀錄也由 `apps/web/tests/wasm-hash.mjs` 用 WASM 比對。
/// 規則或練習對手改變時，用 `UPDATE_HASHES=1 cargo test -p game-wasm` 更新。
#[test]
fn autoplay_hashes_match_the_record() {
    let mut s = Session::default();
    let runs: Vec<Value> = [("valley", VALLEY), ("crossing", CROSSING)]
        .into_iter()
        .flat_map(|m| [1, 2, 3].map(|seed| (m, seed)))
        .map(|((name, map), seed)| {
            let r = ok(
                &mut s,
                json!({ "op": "autoplay", "map": map, "seed": seed }),
            );
            json!({ "map": name, "seed": seed, "hashes": r["hashes"], "outcome": r["outcome"] })
        })
        .collect();
    let actual = serde_json::to_string_pretty(&runs).unwrap() + "\n";
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/autoplay.json");
    if std::env::var_os("UPDATE_HASHES").is_some() {
        std::fs::write(file, &actual).unwrap();
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), actual);
}

#[test]
fn a_full_game_can_be_played_through_json() {
    let mut s = Session::default();
    let mut state = start(&mut s, 5)["state"].take();
    while state["outcome"].is_null() {
        // 每個單位都往離敵方總部最近的可到達格子前進。
        let orders: Vec<Value> = state["units"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|u| {
                let reach = ok(&mut s, json!({ "op": "reach", "unit": u["id"] }));
                let far = |r: &&Value| r["at"][0].as_i64().unwrap();
                let to = reach.as_array().unwrap().iter().max_by_key(far)?.clone();
                Some(json!({ "unit": u["id"], "type": "move", "path": to["path"] }))
            })
            .collect();
        let mut r = ok(&mut s, json!({ "op": "step", "orders": orders }));
        for e in r["events"].as_array().unwrap() {
            assert_ne!(e["type"], "invalid", "尋路產生了不合法的命令：{e}");
        }
        state = r["state"].take();
    }
}

#[test]
fn hidden_enemies_are_not_in_the_reply() {
    let mut s = Session::default();
    let r = start(&mut s, 1);
    assert_eq!(r["state"]["enemies"], json!([]), "開局雙方互相看不到");
    let r = ok(&mut s, json!({ "op": "step", "orders": [] }));
    // 紅軍原地不動，所以視野沒有變；敵軍的每個位置都必須在視野內，其他的要遮住。
    let visible = r["state"]["visible"].as_array().unwrap();
    let foe = |e: &&Value| e["unit"]["side"] == "blue" || e["by"] == "blue";
    let (mut seen, mut hidden) = (0, 0);
    for e in r["events"].as_array().unwrap().iter().filter(foe) {
        let steps = e["steps"].as_array().cloned().unwrap_or_default();
        for at in steps.iter().chain(e.get("at")) {
            if at.is_null() {
                hidden += 1;
            } else {
                assert!(visible.contains(at), "看不到的敵軍不該出現：{e}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0 && hidden > 0, "這一回合應該兩種都有");
}

#[test]
fn bad_requests_get_an_error_instead_of_a_panic() {
    let mut s = Session::default();
    let requests = [
        "",
        "{}",
        r#"{"op":"reach","unit":0}"#,
        r#"{"op":"map","map":"R"}"#,
        r#"{"op":"new","map":"R . B","force":[],"seed":1}"#,
        r#"{"op":"new","map":"R . B","force":[{"kind":"armor","at":[32767,-32768]}],"seed":1}"#,
    ];
    for r in requests {
        assert!(s.call(r.as_bytes()).contains("error"), "{r}");
    }
    start(&mut s, 1);
    let r = ok(
        &mut s,
        json!({ "op": "step", "orders": [{ "unit": 0, "type": "attack", "at": [-32768, 32767] }] }),
    );
    assert_eq!(r["events"][0]["reason"], "OffMap");
}
