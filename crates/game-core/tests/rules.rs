//! 移動衝突以外的規則：命令驗證、戰鬥、視野、城市、勝負與部署。
mod common;
use common::*;
use game_core::*;

const RED0: UnitRef = UnitRef {
    side: Side::Red,
    id: 0,
};
const BLUE0: UnitRef = UnitRef {
    side: Side::Blue,
    id: 0,
};

fn reason_for(kind: Kind, map: Map, start: Hex, orders: &[Order]) -> InvalidReason {
    let mut g = game(map, &[unit(kind, start)], &[]);
    let events = g.step([orders, &[]]).unwrap();
    assert_eq!(g.units(Side::Red)[0].pos, start, "不合法命令視為待命");
    match events.as_slice() {
        [Event::InvalidOrder { reason, .. }] => *reason,
        other => panic!("{other:?}"),
    }
}

#[test]
fn invalid_orders_become_hold() {
    use InvalidReason::*;
    let s = at(5, 4);
    let far = Hex {
        q: i16::MAX,
        r: i16::MIN,
    };
    let e = |i: u8| at(5 + i, 4);
    let cases: [(Vec<Order>, InvalidReason); 10] = [
        (vec![go(9, &[e(1)])], UnknownUnit),
        (vec![go(0, &[e(1)]), go(0, &[e(1)])], DuplicateOrder),
        (vec![go(0, &[])], EmptyPath),
        (vec![go(0, &[far])], OffMap),
        (vec![go(0, &[e(2)])], NotAdjacent),
        (vec![go(0, &[s])], NotAdjacent),
        (vec![go(0, &[e(1), e(2), e(3), e(4)])], TooFar),
        (vec![hit(0, e(2))], OutOfRange),
        (vec![hit(0, s)], OutOfRange),
        (vec![hit(0, far)], OffMap),
    ];
    for (orders, reason) in cases {
        assert_eq!(reason_for(Kind::Infantry, open_field(), s, &orders), reason);
    }
    let river = Map::parse("R . ~ B").unwrap();
    assert_eq!(
        reason_for(Kind::Infantry, river, at(1, 0), &[go(0, &[at(2, 0)])]),
        Impassable
    );
}

#[test]
fn dead_units_cannot_act() {
    let mut g = game(
        open_field(),
        &[unit(Kind::Recon, at(5, 4))],
        &[
            unit(Kind::Artillery, at(7, 4)),
            unit(Kind::Artillery, at(8, 4)),
        ],
    );
    let t = at(5, 4);
    g.step([&[], &[hit(0, t), hit(1, t)]]).unwrap();
    let events = g.step([&[go(0, &[at(4, 4)])], &[]]).unwrap();
    assert_eq!(
        events,
        [Event::InvalidOrder {
            unit: RED0,
            reason: InvalidReason::UnknownUnit
        }]
    );
}

#[test]
fn roads_extend_and_mountains_shorten_movement() {
    let road = Map::parse("R = = = = = = = B").unwrap();
    let cells = |n: u8| (1..=n).map(|c| at(c, 0)).collect::<Vec<_>>();
    // 步兵 9 點：道路每格 2 點，可走 4 格。
    let mut g = game(road.clone(), &[unit(Kind::Infantry, at(0, 0))], &[]);
    g.step([&[go(0, &cells(4))], &[]]).unwrap();
    assert_eq!(g.units(Side::Red)[0].pos, at(4, 0));
    let r = reason_for(Kind::Infantry, road, at(0, 0), &[go(0, &cells(5))]);
    assert_eq!(r, InvalidReason::TooFar);
    // 裝甲 15 點：山地 12 點，只剩 3 點。
    let peak = || Map::parse("R ^ . . B").unwrap();
    let mut g = game(peak(), &[unit(Kind::Armor, at(0, 0))], &[]);
    g.step([&[go(0, &cells(2))], &[]]).unwrap();
    assert_eq!(g.units(Side::Red)[0].pos, at(2, 0));
    let r = reason_for(Kind::Armor, peak(), at(0, 0), &[go(0, &cells(3))]);
    assert_eq!(r, InvalidReason::TooFar);
}

#[test]
fn every_unit_can_enter_any_passable_terrain() {
    use Terrain::*;
    for kind in Kind::ALL {
        for t in [Plain, Forest, Mountain, Road, City] {
            assert!(kind.move_cost(t, false).unwrap() <= kind.move_points());
        }
        assert_eq!(kind.move_cost(River, false), None);
        assert!(kind.move_cost(River, true).unwrap() <= kind.move_points());
    }
}

#[test]
fn damage_matches_hand_calculation() {
    use Kind::*;
    let damage = |kind, hp, target, terrain, roll| {
        let strike = Strike {
            kind,
            hp,
            weakened: false,
        };
        let cover = Cover {
            kind: target,
            terrain,
            fort: 0,
        };
        game_core::damage(strike, cover, roll)
    };
    // 24 × 60 / (28 + 30) = 24.8
    assert_eq!(damage(Infantry, 100, Infantry, Terrain::Plain, 1000), 24);
    // 28 × 1.6 = 44.8；1440 / 74.8 = 19.25
    assert_eq!(damage(Infantry, 100, Infantry, Terrain::City, 1000), 19);
    // 40 × 60 / 58 = 41.38，乘上 0.9 與 1.1
    assert_eq!(damage(Armor, 120, Infantry, Terrain::Plain, 900), 37);
    assert_eq!(damage(Armor, 120, Infantry, Terrain::Plain, 1100), 45);
    // 半血時攻擊減半
    assert_eq!(damage(Armor, 60, Infantry, Terrain::Plain, 1000), 20);
    assert_eq!(damage(Recon, 1, Infantry, Terrain::City, 900), 1, "至少 1");
}

#[test]
fn holding_units_do_not_strike_back() {
    let (a, b) = (at(5, 4), at(6, 4));
    let mut g = game(
        open_field(),
        &[unit(Kind::Infantry, a)],
        &[unit(Kind::Infantry, b)],
    );
    g.step([&[hit(0, b)], &[]]).unwrap();
    assert_eq!(g.units(Side::Red)[0].hp, 100, "沒下令攻擊就不還手");
    assert!(g.units(Side::Blue)[0].hp < 100);
}

#[test]
fn both_units_can_die_in_the_same_step() {
    let (a, b) = (at(5, 4), at(6, 4));
    let red = [unit(Kind::Recon, a), unit(Kind::Armor, at(6, 3))];
    let blue = [unit(Kind::Recon, b), unit(Kind::Armor, at(5, 5))];
    let mut g = game(open_field(), &red, &blue);
    for _ in 0..2 {
        g.step([&[hit(0, b), hit(1, b)], &[hit(0, a), hit(1, a)]])
            .unwrap();
    }
    assert!(Side::ALL.iter().all(|&s| !g.units(s)[0].is_alive()));
    // 兩支偵察兵互換，雙方都得到 80 分；總部每回合 2 分。
    assert_eq!(g.scores(), [84, 84]);
}

#[test]
fn melee_hits_whoever_is_in_the_cell_after_movement() {
    let (a, target, away) = (at(5, 4), at(6, 4), at(7, 4));
    // 目標走開：落空。
    let mut g = game(
        open_field(),
        &[unit(Kind::Infantry, a)],
        &[unit(Kind::Infantry, target)],
    );
    let events = g.step([&[hit(0, target)], &[go(0, &[away])]]).unwrap();
    assert!(events.contains(&Event::Missed {
        attacker: RED0,
        at: target
    }));
    assert_eq!(g.units(Side::Blue)[0].hp, 100);
    // 目標走進來：命中。
    let events = g.step([&[hit(0, target)], &[go(0, &[target])]]).unwrap();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Damaged { target: BLUE0, .. }))
    );
}

#[test]
fn attacks_never_hurt_friends() {
    let mut g = game(
        open_field(),
        &[
            unit(Kind::Infantry, at(5, 4)),
            unit(Kind::Infantry, at(6, 4)),
        ],
        &[],
    );
    g.step([&[hit(0, at(6, 4))], &[]]).unwrap();
    assert_eq!(g.units(Side::Red)[1].hp, 100);
}

#[test]
fn artillery_fires_before_movement_even_when_adjacent() {
    for start in [at(6, 4), at(8, 4)] {
        let mut g = game(
            open_field(),
            &[unit(Kind::Artillery, at(5, 4))],
            &[unit(Kind::Infantry, start)],
        );
        g.step([&[hit(0, start)], &[go(0, &[at(8, 3)])]]).ok();
        assert!(g.units(Side::Blue)[0].hp < 100, "移動躲不過遠程攻擊");
    }
}

#[test]
fn artillery_damage_weakens_the_same_turn_melee() {
    let (a, b) = (at(5, 4), at(6, 4));
    let strike = |with_artillery: bool| {
        let blue = [unit(Kind::Infantry, b), unit(Kind::Artillery, at(8, 4))];
        let mut g = game(open_field(), &[unit(Kind::Infantry, a)], &blue);
        let shots: &[Order] = if with_artillery { &[hit(1, a)] } else { &[] };
        g.step([&[hit(0, b)], shots]).unwrap();
        100 - g.units(Side::Blue)[0].hp
    };
    assert!(strike(true) < strike(false));
}

#[test]
fn fog_hides_distant_units_and_stale_city_owners() {
    let map = Map::parse(
        "R . . . . . . . . .
         . . . . . C . . . .
         . . . . . . . . . B",
    )
    .unwrap();
    let city = at(5, 1);
    let mut g = game(
        map,
        &[unit(Kind::Infantry, at(1, 1))],
        &[unit(Kind::Recon, at(7, 1))],
    );
    assert!(g.observe(Side::Red).enemies.is_empty(), "視野 3，距離 6");
    assert_eq!(g.observe(Side::Blue).enemies.len(), 1, "視野 6，距離 6");

    g.step([&[], &[go(0, &[at(6, 1), city])]]).unwrap();
    assert_eq!(g.city_owner(city), Some(Side::Blue));
    let owner = |g: &Game| {
        let view = g.observe(Side::Red);
        view.cities.into_iter().find(|c| c.pos == city).unwrap()
    };
    assert_eq!(
        (owner(&g).last_known_owner, owner(&g).visible),
        (None, false)
    );
    g.step([&[go(0, &[at(2, 1)])], &[]]).unwrap();
    assert_eq!(
        (owner(&g).last_known_owner, owner(&g).visible),
        (Some(Side::Blue), true)
    );
}

#[test]
fn cities_stay_controlled_after_the_unit_leaves() {
    let map = Map::parse("R . C . . . . B").unwrap();
    let mut g = game(map, &[unit(Kind::Infantry, at(1, 0))], &[]);
    let events = g.step([&[go(0, &[at(2, 0)])], &[]]).unwrap();
    assert!(events.contains(&Event::CityCaptured {
        city: at(2, 0),
        by: Side::Red
    }));
    assert_eq!(g.scores(), [4, 2]);
    g.step([&[go(0, &[at(3, 0)])], &[]]).unwrap();
    assert_eq!(g.scores(), [8, 4]);
}

#[test]
fn holding_the_enemy_headquarters_for_two_turns_wins() {
    let map = || Map::parse("R . . . . B .").unwrap();
    let mut g = game(map(), &[unit(Kind::Infantry, at(4, 0))], &[]);
    g.step([&[go(0, &[at(5, 0)])], &[]]).unwrap();
    assert_eq!(g.outcome(), None);
    let events = g.step([&[], &[]]).unwrap();
    let won = Outcome::Headquarters(Side::Red);
    assert_eq!(g.outcome(), Some(won));
    assert_eq!(events, [Event::GameEnded(won)]);
    assert_eq!(g.step([&[], &[]]), Err(GameOver));

    // 中途離開就重新計算。
    let mut g = game(map(), &[unit(Kind::Infantry, at(4, 0))], &[]);
    for to in [5, 6, 5] {
        g.step([&[go(0, &[at(to, 0)])], &[]]).unwrap();
        assert_eq!(g.outcome(), None);
    }
}

#[test]
fn simultaneous_headquarters_capture_falls_back_to_score() {
    let mut g = game(
        Map::parse("R . . . . C . B").unwrap(),
        &[unit(Kind::Infantry, at(6, 0))],
        &[unit(Kind::Infantry, at(1, 0))],
    );
    g.step([&[go(0, &[at(7, 0)])], &[go(0, &[at(0, 0)])]])
        .unwrap();
    g.step([&[], &[]]).unwrap();
    assert_eq!(g.outcome(), Some(Outcome::Draw));
}

#[test]
fn game_ends_after_the_last_turn() {
    let map = Map::parse("R . C . . . . B").unwrap();
    let mut g = game(map, &[unit(Kind::Infantry, at(1, 0))], &[]);
    g.step([&[go(0, &[at(2, 0)])], &[]]).unwrap();
    for _ in 1..MAX_TURNS {
        assert_eq!(g.outcome(), None);
        g.step([&[], &[]]).unwrap();
    }
    assert_eq!(g.scores(), [480, 240]);
    assert_eq!(g.outcome(), Some(Outcome::Score(Side::Red)));
}

#[test]
fn deployment_is_checked() {
    let new = |red: &[Placement]| Game::new(open_field(), [red, &[]], 0).map(|_| ());
    let inf = |c, r| unit(Kind::Infantry, at(c, r));
    assert_eq!(new(&[inf(0, 0), inf(3, 0)]), Ok(()));
    assert_eq!(new(&[inf(4, 0)]), Err(SetupError::OutsideDeployZone(RED0)));
    let id1 = UnitRef {
        side: Side::Red,
        id: 1,
    };
    assert_eq!(new(&[inf(1, 0), inf(1, 0)]), Err(SetupError::Overlap(id1)));
    let armor = [unit(Kind::Armor, at(1, 0)); 7];
    assert_eq!(new(&armor), Err(SetupError::OverBudget(Side::Red)));
    let river = Map::parse("R ~ . B").unwrap();
    assert_eq!(
        Game::new(river, [&[inf(1, 0)], &[]], 0).map(|_| ()),
        Err(SetupError::Impassable(RED0))
    );
}

#[test]
fn bad_maps_are_rejected() {
    let err = |t: &str| Map::parse(t).unwrap_err();
    assert_eq!(err(""), MapError::Empty);
    assert_eq!(err("R . B\n . ."), MapError::UnevenRow(1));
    assert_eq!(err("R x B"), MapError::UnknownSymbol('x'));
    assert_eq!(err("R . ."), MapError::HeadquartersCount);
    assert_eq!(err("R R B"), MapError::HeadquartersCount);
    assert_eq!(err(&".".repeat(65)), MapError::TooLarge);
    assert_eq!(err(&".\n".repeat(65)), MapError::TooLarge);
}

#[test]
fn shipped_maps_are_symmetric_and_connected() {
    for text in [
        include_str!("../../../maps/crossing.txt"),
        include_str!("../../../maps/skirmish.txt"),
        include_str!("../../../maps/valley.txt"),
    ] {
        let map = Map::parse(text).unwrap();
        assert!(map.is_symmetric());
        let mut seen = vec![map.hq(Side::Red)];
        let mut i = 0;
        while i < seen.len() {
            for (dq, dr) in DIRECTIONS {
                let next = Hex {
                    q: seen[i].q + dq,
                    r: seen[i].r + dr,
                };
                if map.terrain(next).is_some_and(|t| t != Terrain::River) && !seen.contains(&next) {
                    seen.push(next);
                }
            }
            i += 1;
        }
        assert!(map.cities().iter().all(|c| seen.contains(c)));
    }
    let crossing = Map::parse(include_str!("../../../maps/crossing.txt")).unwrap();
    assert_eq!((crossing.width(), crossing.height()), (32, 24));
}
