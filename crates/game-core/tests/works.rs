//! 工事、橋樑與補給。
mod common;
use common::*;
use game_core::*;

fn red(id: u16) -> UnitRef {
    UnitRef {
        side: Side::Red,
        id,
    }
}

fn wait(g: &mut Game, turns: u32) -> Vec<Event> {
    (0..turns)
        .flat_map(|_| g.step([&[], &[]]).unwrap())
        .collect()
}

fn reason(g: &mut Game, o: Order) -> Option<InvalidReason> {
    g.step([&[o], &[]]).unwrap().iter().find_map(|e| match e {
        Event::InvalidOrder { reason, .. } => Some(*reason),
        _ => None,
    })
}

fn fortify(unit: u16) -> Order {
    order(unit, Command::Fortify)
}

fn bridge(unit: u16, to: Hex) -> Order {
    order(unit, Command::BuildBridge(to))
}

/// 河流貫穿中央；紅方在左，藍方在右。
fn river() -> Map {
    Map::parse(
        ". . . ~ . . . . . .
         R . . ~ . . . . . B
         . . . ~ . . . . . .",
    )
    .unwrap()
}

#[test]
fn forts_have_levels_by_kind() {
    let place = [
        unit(Kind::Infantry, at(1, 1)),
        unit(Kind::Engineer, at(2, 1)),
    ];
    let mut g = game(open_field(), &place, &[]);
    let events = g.step([&[fortify(0), fortify(1)], &[]]).unwrap();
    assert!(events.contains(&Event::Fortified {
        unit: red(0),
        at: at(1, 1),
        level: 1
    }));
    assert_eq!(
        reason(&mut g, fortify(0)),
        Some(InvalidReason::CannotFortify)
    );
    assert_eq!(reason(&mut g, fortify(1)), None);
    assert_eq!(g.works(at(2, 1)).fort, 2);
    assert_eq!(
        reason(&mut g, fortify(1)),
        Some(InvalidReason::CannotFortify)
    );
}

#[test]
fn forts_reduce_damage_and_serve_whoever_stands_there() {
    let hit = |fort| {
        damage(
            Strike {
                kind: Kind::Armor,
                hp: 120,
                weakened: false,
            },
            Cover {
                kind: Kind::Infantry,
                terrain: Terrain::Plain,
                fort,
            },
            1000,
        )
    };
    // 2400 / (28 × 1.0 + 30)、(28 × 1.25 + 30)、(28 × 1.5 + 30)
    assert_eq!([hit(0), hit(1), hit(2)], [41, 36, 33]);

    // 紅方築好後離開，藍方進駐，同種子同回合下受到的傷害較低。
    let hp_after = |fortified: bool| {
        let p = at(3, 1);
        let place = [unit(Kind::Infantry, p), unit(Kind::Armor, at(2, 1))];
        let mut g = game(open_field(), &place, &[unit(Kind::Infantry, at(5, 1))]);
        let first: &[Order] = if fortified { &[fortify(0)] } else { &[] };
        g.step([first, &[]]).unwrap();
        g.step([&[go(0, &[at(3, 2)])], &[go(0, &[at(4, 1), p])]])
            .unwrap();
        assert_eq!(g.units(Side::Blue)[0].pos, p);
        g.step([&[common::hit(1, p)], &[]]).unwrap();
        g.units(Side::Blue)[0].hp
    };
    assert!(hp_after(true) > hp_after(false));
}

#[test]
fn a_fort_does_not_protect_in_the_turn_it_is_built() {
    let hp = |orders: &[Order]| {
        let mut g = game(
            open_field(),
            &[unit(Kind::Infantry, at(2, 1))],
            &[unit(Kind::Armor, at(3, 1))],
        );
        g.step([orders, &[hit(0, at(2, 1))]]).unwrap();
        g.units(Side::Red)[0].hp
    };
    assert_eq!(hp(&[fortify(0)]), hp(&[]));
}

#[test]
fn a_builder_killed_earlier_in_the_turn_finishes_nothing() {
    let blue = [6, 7, 8].map(|c| unit(Kind::Artillery, at(c, 1)));
    let mut g = game(open_field(), &[unit(Kind::Engineer, at(5, 1))], &blue);
    let t = at(5, 1);
    let events = g
        .step([&[fortify(0)], &[hit(0, t), hit(1, t), hit(2, t)]])
        .unwrap();
    assert!(!g.units(Side::Red)[0].is_alive());
    assert!(!events.iter().any(|e| matches!(e, Event::Fortified { .. })));
    assert_eq!(g.works(t).fort, 0);
}

#[test]
fn only_engineers_bridge_adjacent_rivers() {
    use InvalidReason::*;
    let place = [
        unit(Kind::Engineer, at(2, 1)),
        unit(Kind::Infantry, at(2, 0)),
    ];
    let mut g = game(river(), &place, &[]);
    let cell = at(3, 1);
    assert_eq!(reason(&mut g, bridge(1, at(3, 0))), Some(NotEngineer));
    assert_eq!(reason(&mut g, bridge(0, at(1, 1))), Some(CannotBridge));
    assert_eq!(reason(&mut g, bridge(0, at(4, 1))), Some(NotAdjacent));
    let far = Hex {
        q: i16::MIN,
        r: i16::MAX,
    };
    assert_eq!(reason(&mut g, bridge(0, far)), Some(OffMap));
    // 架橋的同一回合還不能過河。
    let events = g
        .step([&[bridge(0, cell), go(1, &[at(2, 0), cell])], &[]])
        .unwrap();
    assert!(events.contains(&Event::BridgeBuilt {
        unit: red(0),
        at: cell
    }));
    assert_eq!(reason(&mut g, bridge(0, cell)), Some(CannotBridge));
    assert_eq!(reason(&mut g, go(0, &[cell, at(4, 1)])), None);
    assert_eq!(g.units(Side::Red)[0].pos, at(4, 1));
}

#[test]
fn units_on_a_bridge_cannot_fortify_and_defend_worse() {
    let mut g = game(river(), &[unit(Kind::Engineer, at(2, 1))], &[]);
    g.step([&[bridge(0, at(3, 1))], &[]]).unwrap();
    g.step([&[go(0, &[at(3, 1)])], &[]]).unwrap();
    assert_eq!(
        reason(&mut g, fortify(0)),
        Some(InvalidReason::CannotFortify)
    );
    for kind in Kind::ALL {
        assert!(kind.terrain_guard(Terrain::River) < kind.terrain_guard(Terrain::Plain));
    }
}

#[test]
fn both_sides_can_build_the_same_bridge() {
    let cell = at(3, 1);
    let mut g = game(
        river(),
        &[unit(Kind::Engineer, at(2, 1))],
        &[unit(Kind::Engineer, at(4, 1))],
    );
    let events = g.step([&[bridge(0, cell)], &[bridge(0, cell)]]).unwrap();
    let built = |e: &&Event| matches!(e, Event::BridgeBuilt { .. });
    assert_eq!(events.iter().filter(built).count(), 2);
    assert!(g.works(cell).bridge);
}

/// 迷霧中的橋視為河流，看到後才能走，試走也探查不出來。
#[test]
fn unseen_works_stay_hidden() {
    let cell = at(3, 1);
    let mut g = game(
        river(),
        &[unit(Kind::Artillery, at(0, 0))],
        &[unit(Kind::Engineer, at(4, 1))],
    );
    g.step([&[], &[bridge(0, cell)]]).unwrap();
    assert!(g.observe(Side::Red).works.is_empty());
    assert_eq!(g.observe(Side::Blue).works.len(), 1);
    // 走近後就看得到，而且離開視野後仍記得。
    g.step([&[go(0, &[at(1, 0), at(2, 0)])], &[]]).unwrap();
    let view = g.observe(Side::Red).works;
    assert!(view[0].last_known.bridge && view[0].visible);
    g.step([&[go(0, &[at(1, 0), at(0, 0)])], &[]]).unwrap();
    let view = g.observe(Side::Red).works;
    assert!(view[0].last_known.bridge && !view[0].visible);
}

#[test]
fn roads_extend_supply_and_mountains_shorten_it() {
    let reach = |tile: char| {
        let tiles: String = std::iter::repeat_n(tile, 30).collect();
        let g = game(Map::parse(&format!("R{tiles}B")).unwrap(), &[], &[]);
        g.supply_area(Side::Red)
            .iter()
            .map(|h| h.q)
            .max()
            .unwrap_or(0)
    };
    assert_eq!(
        [reach('='), reach('.'), reach('f'), reach('^'), reach('~')],
        [20, 10, 6, 5, 0]
    );
}

#[test]
fn supply_penalties_follow_the_schedule() {
    // 單位在河對岸，永遠沒有補給。
    let mut g = game(river(), &[unit(Kind::Infantry, at(5, 0))], &[]);
    let me = |g: &Game| (g.units(Side::Red)[0].cut_turns, g.units(Side::Red)[0].hp);
    assert!(wait(&mut g, 1).contains(&Event::SupplyLost { unit: red(0) }));
    assert_eq!(me(&g), (1, 100));
    wait(&mut g, 2);
    assert_eq!(me(&g), (3, 100));
    let events = wait(&mut g, 1);
    assert_eq!(me(&g), (4, 85));
    assert_eq!(
        events,
        [Event::Starved {
            unit: red(0),
            amount: 15
        }]
    );
    // 每回合 15：再 6 回合後消滅，藍方得到花費 100 分。
    let before = g.scores()[1];
    let events = wait(&mut g, 6);
    assert!(events.iter().any(|e| matches!(e, Event::Destroyed { .. })));
    assert_eq!(g.scores()[1], before + 6 * CITY_POINTS + 100);
}

#[test]
fn weakened_attack_starts_after_two_cut_turns() {
    // 同一種子、同一回合，只差在攻擊者有沒有補給。
    let dealt = |turns: u32, supplied: bool| {
        let text = if supplied {
            "R . . C . . . . . B"
        } else {
            "R . ~ . . . . . . B"
        };
        let mut g = game(
            Map::parse(text).unwrap(),
            &[unit(Kind::Armor, at(4, 0))],
            &[unit(Kind::Infantry, at(5, 0))],
        );
        if supplied {
            g.step([&[go(0, &[at(3, 0)])], &[]]).unwrap();
            g.step([&[go(0, &[at(4, 0)])], &[]]).unwrap();
            wait(&mut g, turns.saturating_sub(2));
        } else {
            wait(&mut g, turns);
        }
        g.step([&[hit(0, at(5, 0))], &[]]).unwrap();
        100 - g.units(Side::Blue)[0].hp
    };
    let (weak, strong) = (dealt(2, false), dealt(2, true));
    assert!(
        weak < strong && weak * 10 <= strong * 7 + 10,
        "{weak} {strong}"
    );
    // 只斷 1 回合還不受影響：41 × 0.9 以上。
    assert!(dealt(1, false) >= 37);
    let rate = |weakened| {
        damage(
            Strike {
                kind: Kind::Armor,
                hp: 120,
                weakened,
            },
            Cover {
                kind: Kind::Infantry,
                terrain: Terrain::Plain,
                fort: 0,
            },
            1000,
        )
    };
    assert_eq!((rate(false), rate(true)), (41, 28));
}

#[test]
fn an_enemy_on_the_bridge_cuts_supply_until_it_leaves() {
    let cell = at(3, 1);
    let mut g = game(
        river(),
        &[
            unit(Kind::Engineer, at(2, 1)),
            unit(Kind::Infantry, at(5, 0)),
        ],
        &[unit(Kind::Recon, at(4, 2))],
    );
    // 橋在第 5 步完成，同一回合的補給就能通過。
    g.step([&[bridge(0, cell)], &[]]).unwrap();
    assert_eq!(g.units(Side::Red)[1].cut_turns, 0);
    let events = g.step([&[], &[go(0, &[cell])]]).unwrap();
    assert!(events.contains(&Event::SupplyLost { unit: red(1) }));
    let events = g.step([&[], &[go(0, &[at(4, 2)])]]).unwrap();
    assert!(events.contains(&Event::SupplyRestored { unit: red(1) }));
    assert_eq!(g.units(Side::Red)[1].cut_turns, 0);
}

#[test]
fn an_occupied_or_lost_city_gives_no_supply() {
    let mut g = game(
        Map::parse("R . . . . B").unwrap(),
        &[],
        &[unit(Kind::Infantry, at(1, 0))],
    );
    g.step([&[], &[go(0, &[at(0, 0)])]]).unwrap();
    assert!(g.supply_area(Side::Red).is_empty());
    // 占領的城市改為補給新的控制者。
    assert!(g.supply_area(Side::Blue).contains(&at(0, 0)));
}

/// 橋上的單位陣亡後，同一回合的補給就恢復。
#[test]
fn killing_the_blocker_restores_supply_in_the_same_turn() {
    let cell = at(3, 1);
    let mut g = game(
        river(),
        &[
            unit(Kind::Engineer, at(2, 1)),
            unit(Kind::Armor, at(4, 1)),
            unit(Kind::Armor, at(4, 0)),
        ],
        &[unit(Kind::Recon, at(4, 2))],
    );
    g.step([&[bridge(0, cell)], &[]]).unwrap();
    g.step([&[], &[go(0, &[cell])]]).unwrap();
    assert_eq!(g.units(Side::Red)[1].cut_turns, 1);
    let events = g.step([&[hit(1, cell), hit(2, cell)], &[]]).unwrap();
    assert!(!g.units(Side::Blue)[0].is_alive());
    assert!(events.contains(&Event::SupplyRestored { unit: red(1) }));
}
