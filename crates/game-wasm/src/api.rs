//! JSON 請求與回應。真人固定是紅方；回應只包含玩家看得到的資訊，對戰結束後才公開全圖。

use std::collections::{BTreeMap, BTreeSet};

use game_core::*;
use replay::{Playback, Replay};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::path::Paths;
use crate::{lesson::Lesson, practice, viewer};

const ME: Side = Side::Red;

/// 介面使用（欄, 列）。
pub(crate) type Cell = [i16; 2];

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Rules,
    Map {
        map: String,
    },
    /// 指揮官在部署前收到的輸入。
    InitInput {
        map: String,
        seed: u32,
        side: SideDto,
    },
    /// `enemy` 是藍方指揮官輸出的部署；沒有就由練習對手代打。
    New {
        map: String,
        force: ForceDto,
        seed: u32,
        enemy: Option<String>,
    },
    /// 開始一堂教學課，編號從 1 開始。
    Lesson {
        number: usize,
    },
    /// 指揮官在下一回合收到的輸入。
    TurnInput {
        side: SideDto,
    },
    Reach {
        unit: u16,
    },
    Forecast {
        unit: u16,
        at: Cell,
    },
    /// `enemy` 是藍方指揮官輸出的命令。
    Step {
        orders: OrdersDto,
        enemy: Option<String>,
    },
    /// 把打完的對戰存成重播檔。
    SaveReplay,
    /// 載入並驗證重播。
    OpenReplay {
        file: String,
        maps: Vec<viewer::NamedMap>,
    },
    /// 重播中某一回合結束後的局面。
    Frame {
        turn: usize,
        view: viewer::View,
    },
    /// 練習對手自己打自己，只回傳每回合的狀態雜湊，用來比對平台。
    Autoplay {
        map: String,
        seed: u32,
    },
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum KindDto {
    Infantry,
    Armor,
    Artillery,
    Recon,
    Engineer,
}

impl From<Kind> for KindDto {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Infantry => KindDto::Infantry,
            Kind::Armor => KindDto::Armor,
            Kind::Artillery => KindDto::Artillery,
            Kind::Recon => KindDto::Recon,
            Kind::Engineer => KindDto::Engineer,
        }
    }
}

impl From<KindDto> for Kind {
    fn from(k: KindDto) -> Self {
        match k {
            KindDto::Infantry => Kind::Infantry,
            KindDto::Armor => Kind::Armor,
            KindDto::Artillery => Kind::Artillery,
            KindDto::Recon => Kind::Recon,
            KindDto::Engineer => Kind::Engineer,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct PlacementDto {
    kind: KindDto,
    at: Cell,
}

#[derive(Deserialize)]
struct OrderDto {
    unit: u16,
    #[serde(flatten)]
    command: CommandDto,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum CommandDto {
    Hold,
    Move { path: Vec<Cell> },
    Attack { at: Cell },
    Fortify,
    BuildBridge { at: Cell },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SideDto {
    Red,
    Blue,
}

impl From<SideDto> for Side {
    fn from(s: SideDto) -> Self {
        match s {
            SideDto::Red => Side::Red,
            SideDto::Blue => Side::Blue,
        }
    }
}

/// 真人的部署，或指揮官輸出的位元組（十六進位）。
#[derive(Deserialize)]
#[serde(untagged)]
enum ForceDto {
    Bot(String),
    Human(Vec<PlacementDto>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OrdersDto {
    Bot(String),
    Human(Vec<OrderDto>),
}

/// 進行中的對戰，保留重建重播需要的內容。
struct Match {
    game: Game,
    seed: u64,
    forces: [Vec<Placement>; 2],
    turns: Vec<[Vec<Order>; 2]>,
    enemy: Enemy,
}

#[derive(Clone, Copy)]
enum Enemy {
    Practice,
    /// 每回合由呼叫端提供輸出。
    Bot,
    Lesson(&'static Lesson),
}

#[derive(Default)]
pub struct Session {
    current: Option<Match>,
    replay: Option<Playback>,
}

impl Session {
    /// 一律回傳 JSON：成功為 `{"ok": …}`，失敗為 `{"error": "…"}`。
    pub fn call(&mut self, request: &[u8]) -> String {
        let reply = serde_json::from_slice(request)
            .map_err(|e| format!("看不懂的請求：{e}"))
            .and_then(|r| self.handle(r));
        match reply {
            Ok(value) => json!({ "ok": value }),
            Err(message) => json!({ "error": message }),
        }
        .to_string()
    }

    fn handle(&mut self, request: Request) -> Result<Value, String> {
        match request {
            Request::Rules => Ok(rules()),
            Request::Map { map } => Ok(describe_map(&parse_map(&map)?)),
            Request::InitInput { map, seed, side } => {
                let map = parse_map(&map)?;
                let input = bot_input::init_input(&map, u64::from(seed), side.into());
                Ok(json!(viewer::to_hex(&input)))
            }
            Request::TurnInput { side } => {
                let m = self.current.as_ref().ok_or(NO_GAME)?;
                let input = bot_input::turn_input(&m.game, m.seed, side.into());
                Ok(json!(viewer::to_hex(&input)))
            }
            Request::Lesson { number } => {
                let lesson = Lesson::get(number).ok_or("沒有這堂課")?;
                let game = lesson.start()?;
                let reply = json!({
                    "map": describe_map(game.map()),
                    "state": state(&game),
                    "turns": lesson.turns,
                });
                self.current = Some(Match {
                    game,
                    seed: 0,
                    forces: [vec![], vec![]],
                    turns: vec![],
                    enemy: Enemy::Lesson(lesson),
                });
                Ok(reply)
            }
            Request::New {
                map,
                force,
                seed,
                enemy,
            } => {
                let map = parse_map(&map)?;
                let red: Vec<Placement> = match force {
                    ForceDto::Bot(output) => bot_force(&map, &output, Side::Red)?,
                    ForceDto::Human(force) => force
                        .iter()
                        .map(|p| {
                            let pos = hex(p.at);
                            let kind = p.kind.into();
                            Placement { kind, pos }
                        })
                        .collect(),
                };
                if red.is_empty() {
                    return Err("至少要部署一個單位".into());
                }
                let (blue, enemy) = match enemy {
                    Some(output) => (bot_force(&map, &output, Side::Blue)?, Enemy::Bot),
                    None => (practice::deploy(&map, Side::Blue), Enemy::Practice),
                };
                let seed = u64::from(seed);
                let game = Game::new(map, [&red, &blue], seed).map_err(setup_error)?;
                let state = state(&game);
                self.current = Some(Match {
                    game,
                    seed,
                    forces: [red, blue],
                    turns: vec![],
                    enemy,
                });
                Ok(json!({ "state": state }))
            }
            Request::Reach { unit } => {
                let game = self.game()?;
                let view = game.observe(ME);
                let me = own(&view, unit)?;
                Ok(json!(reach(game, &view, me)))
            }
            Request::Forecast { unit, at } => {
                let game = self.game()?;
                Ok(forecast(game, unit, hex(at))?)
            }
            Request::Step { orders, enemy } => {
                let m = self.current.as_mut().ok_or(NO_GAME)?;
                let game = &mut m.game;
                let red = match orders {
                    OrdersDto::Bot(output) => bot_orders(&output, Side::Red)?,
                    OrdersDto::Human(orders) => orders.into_iter().map(order).collect(),
                };
                let blue = match (m.enemy, enemy) {
                    (Enemy::Bot, Some(output)) => bot_orders(&output, Side::Blue)?,
                    (Enemy::Bot, None) => return Err("缺少藍方的命令".into()),
                    (Enemy::Practice, _) => {
                        practice::orders(game.map(), Side::Blue, &game.observe(Side::Blue))
                    }
                    (Enemy::Lesson(lesson), _) => lesson.blue_orders(game),
                };
                let before = game.clone();
                let events = game
                    .step([&red, &blue])
                    .map_err(|GameOver| "這場已經結束")?;
                m.turns.push([red, blue]);
                let passed = match m.enemy {
                    Enemy::Lesson(lesson) => lesson.result(game),
                    _ => None,
                };
                let events: Vec<Value> = events
                    .iter()
                    .filter_map(|e| report(&before, game, e, Some(ME)))
                    .collect();
                Ok(json!({ "state": state(game), "events": events, "passed": passed }))
            }
            Request::SaveReplay => {
                let m = self.current.as_ref().ok_or(NO_GAME)?;
                let [red, blue] = &m.forces;
                let map = m.game.map();
                // 沒打完的對戰與教學都會在這裡被拒絕。
                let replay = Replay::record(map, m.seed, [red, blue], &m.turns, [None, None])
                    .map_err(|_| "這場還沒打完，不能存成重播")?;
                Ok(json!(viewer::to_hex(&replay.encode())))
            }
            Request::OpenReplay { file, maps } => {
                let (replay, info) = viewer::open(&file, &maps)?;
                self.replay = Some(replay);
                Ok(info)
            }
            Request::Frame { turn, view } => {
                let replay = self.replay.as_ref().ok_or("還沒有載入重播")?;
                viewer::frame(replay, turn, view)
            }
            Request::Autoplay { map, seed } => {
                let map = parse_map(&map)?;
                let forces = Side::ALL.map(|s| practice::deploy(&map, s));
                let mut game = Game::new(map, [&forces[0], &forces[1]], u64::from(seed))
                    .map_err(setup_error)?;
                let mut hashes = vec![format!("{:016x}", game.state_hash())];
                while game.outcome().is_none() {
                    let o = Side::ALL.map(|s| practice::orders(game.map(), s, &game.observe(s)));
                    game.step([&o[0], &o[1]]).expect("迴圈條件已確認未結束");
                    hashes.push(format!("{:016x}", game.state_hash()));
                }
                Ok(json!({ "hashes": hashes, "outcome": game.outcome().map(outcome) }))
            }
        }
    }

    fn game(&self) -> Result<&Game, String> {
        let current = self.current.as_ref();
        current.map(|m| &m.game).ok_or_else(|| NO_GAME.into())
    }
}

const NO_GAME: &str = "還沒有開始對戰";

const SIDE_NAMES: [&str; 2] = ["紅軍", "藍軍"];

fn bot_force(map: &Map, output: &str, side: Side) -> Result<Vec<Placement>, String> {
    let name = SIDE_NAMES[side.index()];
    let bytes = viewer::from_hex(output).ok_or("輸出不是十六進位文字")?;
    let force = bot_abi::decode_force(&bytes)
        .map_err(|e| format!("{name}的程式送出格式錯誤的部署：{e:?}"))?;
    let mut forces: [&[Placement]; 2] = [&[], &[]];
    forces[side.index()] = &force;
    Game::new(map.clone(), forces, 0)
        .map_err(|e| format!("{name}的部署不合規則：{}", setup_error(e)))?;
    Ok(force)
}

fn bot_orders(output: &str, side: Side) -> Result<Vec<Order>, String> {
    let name = SIDE_NAMES[side.index()];
    let bytes = viewer::from_hex(output).ok_or("輸出不是十六進位文字")?;
    bot_abi::decode_orders(&bytes).map_err(|e| format!("{name}的程式送出格式錯誤的命令：{e:?}"))
}

pub(crate) fn cell(h: Hex) -> Cell {
    [h.q + h.r / 2, h.r]
}

/// 任何數字都能轉換；超出範圍的座標由引擎判定為不合法。
fn hex([col, row]: Cell) -> Hex {
    Hex {
        q: col.saturating_sub(row / 2),
        r: row,
    }
}

fn order(o: OrderDto) -> Order {
    let command = match o.command {
        CommandDto::Hold => Command::Hold,
        CommandDto::Move { path } => Command::Move(path.into_iter().map(hex).collect()),
        CommandDto::Attack { at } => Command::Attack(hex(at)),
        CommandDto::Fortify => Command::Fortify,
        CommandDto::BuildBridge { at } => Command::BuildBridge(hex(at)),
    };
    Order {
        unit: o.unit,
        command,
    }
}

pub(crate) fn side(s: Side) -> &'static str {
    match s {
        Side::Red => "red",
        Side::Blue => "blue",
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

const TERRAINS: [Terrain; 6] = [
    Terrain::Plain,
    Terrain::Road,
    Terrain::Forest,
    Terrain::Mountain,
    Terrain::City,
    Terrain::River,
];

pub(crate) fn outcome(o: Outcome) -> Value {
    match o {
        Outcome::Headquarters(s) => json!({ "winner": side(s), "by": "headquarters" }),
        Outcome::Score(s) => json!({ "winner": side(s), "by": "score" }),
        Outcome::Draw => json!({ "winner": null, "by": "draw" }),
    }
}

pub(crate) fn parse_map(text: &str) -> Result<Map, String> {
    Map::parse(text).map_err(|e| format!("地圖格式錯誤：{e:?}"))
}

fn setup_error(e: SetupError) -> String {
    match e {
        SetupError::OverBudget(_) => "超出預算".into(),
        SetupError::OutsideDeployZone(_) => "有單位在部署區外".into(),
        SetupError::Overlap(_) => "有兩個單位放在同一格".into(),
        SetupError::Impassable(_) => "有單位放在不能通行的格子".into(),
        SetupError::TooManyUnits(_) => "單位太多".into(),
    }
}

/// 介面需要的數值都由引擎提供，網頁不另外抄一份。
fn rules() -> Value {
    let kinds: Vec<Value> = Kind::ALL
        .into_iter()
        .map(|k| {
            let by_terrain = |f: &dyn Fn(Terrain) -> Option<u32>| -> BTreeMap<_, _> {
                TERRAINS.iter().map(|&t| (terrain(t), f(t))).collect()
            };
            json!({
                "kind": KindDto::from(k),
                "hp": k.max_hp(),
                "attack": k.attack(),
                "defense": k.defense(),
                "movement": k.movement(),
                "points": k.move_points(),
                "sight": k.sight(),
                "range": k.range(),
                "cost": k.cost(),
                "max_fort": k.max_fort(),
                "move_cost": by_terrain(&|t| k.move_cost(t, true)),
                "guard": by_terrain(&|t| Some(k.terrain_guard(t))),
            })
        })
        .collect();
    json!({
        "engine": ENGINE_VERSION,
        "budget": BUDGET,
        "max_turns": MAX_TURNS,
        "city_points": CITY_POINTS,
        "hq_hold": HQ_HOLD_TURNS,
        "weakened_after": WEAKENED_AFTER,
        "weakened_attack": WEAKENED_ATTACK,
        "starve_after": STARVE_AFTER,
        "starve_percent": STARVE_PERCENT,
        "kinds": kinds,
    })
}

pub(crate) fn describe_map(map: &Map) -> Value {
    let tiles: Vec<&str> = cells(map)
        .map(|h| terrain(map.terrain(h).expect("在地圖內")))
        .collect();
    let suggested: Vec<PlacementDto> = practice::deploy(map, ME)
        .into_iter()
        .map(|p| PlacementDto {
            kind: p.kind.into(),
            at: cell(p.pos),
        })
        .collect();
    json!({
        "width": map.width(),
        "height": map.height(),
        "terrain": tiles,
        "hq": Side::ALL.map(|s| cell(map.hq(s))),
        "zone": practice::deploy_zone(map, ME).into_iter().map(cell).collect::<Vec<_>>(),
        "suggested": suggested,
    })
}

fn unit_json(u: &Unit) -> Value {
    json!({
        "id": u.id,
        "kind": KindDto::from(u.kind),
        "hp": u.hp,
        "at": cell(u.pos),
        "blocked": u.blocked,
        "cut": u.cut_turns,
    })
}

pub(crate) fn cells(map: &Map) -> impl Iterator<Item = Hex> {
    let width = map.width();
    (0..map.height()).flat_map(move |r| (0..width).map(move |c| Hex::from_offset(c, r)))
}

/// 玩家看到的局面；結束後公開全圖。
fn state(game: &Game) -> Value {
    snapshot(game, game.outcome().is_none().then_some(ME))
}

/// `view` 看得到的局面，`None` 是全知視角。
pub(crate) fn snapshot(game: &Game, view: Option<Side>) -> Value {
    let map = game.map();
    let sees = |h: Hex| view.is_none_or(|s| game.is_visible(s, h));
    let units = |s: Side| -> Vec<Value> {
        let own = view.is_none_or(|v| v == s);
        game.living(s)
            .filter(|u| own || sees(u.pos))
            .map(|u| {
                if own {
                    return unit_json(u);
                }
                // 不透露敵軍的補給與受阻狀態。
                json!({ "id": u.id, "kind": KindDto::from(u.kind), "hp": u.hp, "at": cell(u.pos) })
            })
            .collect()
    };
    let observed = view.map(|s| game.observe(s));
    let supply = |s: Side| -> Vec<Cell> {
        let area = match &observed {
            None => game.supply_area(s),
            // 看不到的敵軍與城市可能讓實際範圍不同，所以只估計己方。
            Some(o) if view == Some(s) => {
                let bridges = known_bridges(o);
                let owned = o.cities.iter().filter(|c| c.last_known_owner == view);
                let blockers = o.enemies.iter().map(|e| e.pos);
                supply_area(map, owned.map(|c| c.pos), blockers, |h| {
                    bridges.contains(&h)
                })
            }
            Some(_) => vec![],
        };
        area.into_iter().map(cell).collect()
    };
    let cities: Vec<Value> = match &observed {
        None => map
            .cities()
            .iter()
            .map(|&c| json!({ "at": cell(c), "owner": game.city_owner(c).map(side), "visible": true }))
            .collect(),
        Some(o) => o
            .cities
            .iter()
            .map(|c| json!({ "at": cell(c.pos), "owner": c.last_known_owner.map(side), "visible": c.visible }))
            .collect(),
    };
    let works: Vec<(Hex, Works)> = match &observed {
        None => cells(map).map(|h| (h, game.works(h))).collect(),
        Some(o) => o.works.iter().map(|w| (w.pos, w.last_known)).collect(),
    };
    json!({
        "turn": game.turns_played(),
        "scores": game.scores(),
        "units": units(Side::Red),
        "enemies": units(Side::Blue),
        "cities": cities,
        "works": works.iter().filter(|(_, w)| w.bridge || w.fort > 0).map(|(at, w)| json!({
            "at": cell(*at), "fort": w.fort, "bridge": w.bridge,
        })).collect::<Vec<_>>(),
        "visible": cells(map).filter(|&h| sees(h)).map(cell).collect::<Vec<_>>(),
        "supply": Side::ALL.map(supply),
        "outcome": game.outcome().map(outcome),
        "hash": format!("{:016x}", game.state_hash()),
    })
}

fn known_bridges(view: &Observation) -> BTreeSet<Hex> {
    let bridges = view.works.iter().filter(|w| w.last_known.bridge);
    bridges.map(|w| w.pos).collect()
}

fn own(view: &Observation, unit: u16) -> Result<&Unit, String> {
    view.units
        .iter()
        .find(|u| u.id == unit)
        .ok_or_else(|| "找不到這個單位".into())
}

#[derive(Serialize)]
struct Reach {
    at: Cell,
    path: Vec<Cell>,
    cost: u32,
    /// 只能穿過友軍抵達；友軍沒有離開時會被擋下。
    crowded: bool,
}

fn reach(game: &Game, view: &Observation, me: &Unit) -> Vec<Reach> {
    let bridges = known_bridges(view);
    let friends: BTreeSet<Hex> = view.units.iter().map(|u| u.pos).collect();
    let enemies: BTreeSet<Hex> = view.enemies.iter().map(|e| e.pos).collect();
    let search = |avoid_friends: bool| {
        Paths::search(
            game.map(),
            me.kind,
            me.pos,
            me.kind.move_points(),
            |h| bridges.contains(&h),
            |h| enemies.contains(&h) || (avoid_friends && friends.contains(&h)),
        )
    };
    let (clear, any) = (search(true), search(false));
    any.destinations()
        .map(|to| {
            let crowded = clear.cost(to).is_none();
            let paths = if crowded { &any } else { &clear };
            Reach {
                at: cell(to),
                path: paths.to(to).into_iter().map(cell).collect(),
                cost: paths.cost(to).expect("來自同一次搜尋"),
                crowded,
            }
        })
        .collect()
}

/// 預估傷害範圍。看不到敵軍時為 `null`。
fn forecast(game: &Game, unit: u16, at: Hex) -> Result<Value, String> {
    let view = game.observe(ME);
    let me = own(&view, unit)?;
    let Some(target) = view.enemies.iter().find(|e| e.pos == at) else {
        return Ok(Value::Null);
    };
    let strike = Strike {
        kind: me.kind,
        hp: me.hp,
        weakened: me.cut_turns >= WEAKENED_AFTER,
    };
    let cover = Cover {
        kind: target.kind,
        terrain: game.map().terrain(at).expect("敵軍在地圖內"),
        fort: game.works(at).fort,
    };
    let [min, max] = [ROLL_MIN, ROLL_MAX].map(|r| damage(strike, cover, r));
    Ok(json!({ "min": min, "max": max, "hp": target.hp }))
}

/// 把引擎事件轉成 `view` 能知道的版本；完全看不到的事件回傳 `None`。
pub(crate) fn report(
    before: &Game,
    after: &Game,
    event: &Event,
    view: Option<Side>,
) -> Option<Value> {
    let seen = |h: Hex| view.is_none_or(|s| before.is_visible(s, h) || after.is_visible(s, h));
    let mine = |u: UnitRef| view.is_none_or(|s| s == u.side);
    let kind = |u: UnitRef| KindDto::from(before.units(u.side)[usize::from(u.id)].kind);
    let name = |u: UnitRef| json!({ "side": side(u.side), "id": u.id, "kind": kind(u) });
    let place = |u: UnitRef| after.units(u.side)[usize::from(u.id)].pos;
    let known = |u: UnitRef| mine(u) || seen(place(u));
    Some(match event {
        Event::InvalidOrder { unit, reason } if mine(*unit) => {
            let exists = before.units(unit.side).len() > usize::from(unit.id);
            json!({
                "type": "invalid",
                "unit": exists.then(|| name(*unit)),
                "reason": format!("{reason:?}"),
            })
        }
        Event::Damaged {
            attacker,
            target,
            amount,
        } if known(*attacker) || known(*target) => {
            let shown = known(*attacker);
            json!({
                "type": "damaged",
                "attacker": shown.then(|| name(*attacker)),
                "from": shown.then(|| cell(place(*attacker))),
                "ranged": before.units(attacker.side)[usize::from(attacker.id)].kind.is_ranged(),
                "target": name(*target),
                // 遠程在移動前結算，近戰在移動後結算。
                "at": cell(if before.units(attacker.side)[usize::from(attacker.id)].kind.is_ranged() {
                    before.units(target.side)[usize::from(target.id)].pos
                } else {
                    place(*target)
                }),
                "amount": amount,
            })
        }
        Event::Missed { attacker, at } if known(*attacker) => {
            json!({
                "type": "missed", "attacker": name(*attacker), "at": cell(*at),
                "from": cell(place(*attacker)),
                "ranged": before.units(attacker.side)[usize::from(attacker.id)].kind.is_ranged(),
            })
        }
        Event::Destroyed { unit, at } if mine(*unit) || seen(*at) => {
            json!({ "type": "destroyed", "unit": name(*unit), "at": cell(*at) })
        }
        Event::Moved { unit, from, path } => {
            // 敵軍只顯示看得到的路段；`null` 保留小步的時間點。
            let steps: Vec<Option<Cell>> = std::iter::once(from)
                .chain(path)
                .map(|&h| (mine(*unit) || seen(h)).then(|| cell(h)))
                .collect();
            if steps.iter().all(Option::is_none) {
                return None;
            }
            json!({ "type": "moved", "unit": name(*unit), "steps": steps })
        }
        Event::Blocked { unit, wanted } if mine(*unit) => {
            json!({ "type": "blocked", "unit": name(*unit), "at": cell(*wanted) })
        }
        Event::CityCaptured { city, by } if view == Some(*by) || seen(*city) => {
            json!({ "type": "captured", "by": side(*by), "at": cell(*city) })
        }
        Event::Fortified { unit, at, level } if mine(*unit) || seen(*at) => {
            json!({ "type": "fortified", "unit": name(*unit), "at": cell(*at), "level": level })
        }
        Event::BridgeBuilt { unit, at } if mine(*unit) || seen(*at) => {
            json!({ "type": "bridge", "unit": name(*unit), "at": cell(*at) })
        }
        Event::SupplyLost { unit } if mine(*unit) => {
            json!({ "type": "supply_lost", "unit": name(*unit) })
        }
        Event::SupplyRestored { unit } if mine(*unit) => {
            json!({ "type": "supply_restored", "unit": name(*unit) })
        }
        Event::Starved { unit, amount } if mine(*unit) => {
            json!({ "type": "starved", "unit": name(*unit), "amount": amount })
        }
        _ => return None,
    })
}
