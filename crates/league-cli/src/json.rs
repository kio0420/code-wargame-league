//! 把二進位訊息與對戰紀錄轉成方便閱讀的 JSON。座標一律是 [欄, 列]。
use bot_abi::{Init, Turn, decode_force, decode_orders};
use bot_host::MatchRecord;
use game_core::{Command, Hex, Kind, Order, Placement, Side, Terrain};
use serde_json::{Value, json};

pub fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).expect("可以序列化")
}

/// 轉換一則二進位訊息，種類由開頭判斷。
pub fn message(bytes: &[u8]) -> Result<Value, String> {
    let why = |e| format!("格式錯誤：{e:?}");
    match bytes.get(4) {
        Some(1) => Init::decode(bytes).map(|m| init(&m)).map_err(why),
        Some(2) => decode_force(bytes)
            .map(|f| json!({ "type": "force", "units": force(&f) }))
            .map_err(why),
        // 陣營只影響內部表示，輸出一律用 own / enemy。
        Some(3) => Turn::decode(bytes, Side::Red)
            .map(|m| turn(&m))
            .map_err(why),
        Some(4) => decode_orders(bytes)
            .map(|o| json!({ "type": "orders", "orders": orders(&o) }))
            .map_err(why),
        _ => Err("不是聯賽的二進位訊息".into()),
    }
}

pub fn record(r: &MatchRecord) -> Value {
    json!({
        "engine_version": game_core::ENGINE_VERSION,
        "abi_version": bot_abi::ABI_VERSION,
        "seed": r.seed.to_string(),
        "winner": r.winner.map(side),
        "outcome": match r.outcome {
            Some(game_core::Outcome::Headquarters(_)) => "headquarters",
            Some(_) => "score",
            None => "forfeit",
        },
        "scores": r.scores,
        "forfeits": r.forfeits.each_ref().map(|f| f.as_ref().map(|f| json!({
            "turn": f.turn, "reason": f.failure.to_string(),
        }))),
        "forces": r.forces.each_ref().map(|f| force(f)),
        "init_fuel": r.init_fuel,
        "turns": r.turns.iter().map(|t| json!({
            "orders": t.orders.each_ref().map(|o| orders(o)),
            "fuel": t.fuel,
            "state_hash": format!("{:016x}", t.state_hash),
        })).collect::<Vec<_>>(),
    })
}

fn init(m: &Init) -> Value {
    let width = usize::from(m.width).max(1);
    let rows: Vec<Vec<&str>> = m
        .terrain
        .chunks(width)
        .map(|row| row.iter().map(|&t| terrain(t)).collect())
        .collect();
    json!({
        "type": "init",
        "engine_version": m.engine_version,
        "side": side(m.side),
        "max_turns": m.max_turns,
        "budget": m.budget,
        "deploy_radius": m.deploy_radius,
        "seed": m.seed.to_string(),
        "own_hq": cell(m.own_hq),
        "enemy_hq": cell(m.enemy_hq),
        "terrain": rows,
    })
}

fn turn(m: &Turn) -> Value {
    json!({
        "type": "turn",
        "turn": m.turn,
        "seed": m.seed.to_string(),
        "own_score": m.own_score,
        "enemy_score": m.enemy_score,
        "units": m.units.iter().map(|u| json!({
            "id": u.id, "kind": kind(u.kind), "at": cell(u.pos), "hp": u.hp,
            "cut_turns": u.cut_turns, "blocked": u.blocked,
        })).collect::<Vec<_>>(),
        "enemies": m.enemies.iter().map(|e| json!({
            "id": e.id, "kind": kind(e.kind), "at": cell(e.pos), "hp": e.hp,
        })).collect::<Vec<_>>(),
        "cities": m.cities.iter().map(|c| json!({
            "at": cell(c.pos), "visible": c.visible,
            "owner": match c.owner {
                None => "none",
                Some(Side::Red) => "own",
                Some(Side::Blue) => "enemy",
            },
        })).collect::<Vec<_>>(),
        "works": m.works.iter().map(|w| json!({
            "at": cell(w.pos), "visible": w.visible,
            "fort": w.works.fort, "bridge": w.works.bridge,
        })).collect::<Vec<_>>(),
    })
}

fn force(f: &[Placement]) -> Vec<Value> {
    f.iter()
        .map(|p| json!({ "kind": kind(p.kind), "at": cell(p.pos) }))
        .collect()
}

fn orders(orders: &[Order]) -> Vec<Value> {
    orders
        .iter()
        .map(|o| match &o.command {
            Command::Hold => json!({ "unit": o.unit, "do": "hold" }),
            Command::Move(path) => json!({
                "unit": o.unit, "do": "move",
                "path": path.iter().map(|&h| cell(h)).collect::<Vec<_>>(),
            }),
            Command::Attack(h) => json!({ "unit": o.unit, "do": "attack", "at": cell(*h) }),
            Command::Fortify => json!({ "unit": o.unit, "do": "fortify" }),
            Command::BuildBridge(h) => json!({ "unit": o.unit, "do": "bridge", "at": cell(*h) }),
        })
        .collect()
}

fn cell(h: Hex) -> [i32; 2] {
    let row = i32::from(h.r);
    [i32::from(h.q) + row.div_euclid(2), row]
}

fn side(s: Side) -> &'static str {
    ["red", "blue"][s.index()]
}

fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Infantry => "infantry",
        Kind::Armor => "armor",
        Kind::Recon => "recon",
        Kind::Artillery => "artillery",
        Kind::Engineer => "engineer",
    }
}

fn terrain(t: Terrain) -> &'static str {
    match t {
        Terrain::Plain => "plain",
        Terrain::Forest => "forest",
        Terrain::Mountain => "mountain",
        Terrain::River => "river",
        Terrain::Road => "road",
        Terrain::City => "city",
    }
}
