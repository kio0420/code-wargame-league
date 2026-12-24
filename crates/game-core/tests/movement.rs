//! RULES.md 衝突情況表 M01–M22，每列一個測試，外加必須永遠成立的性質。
mod common;
use common::*;
use game_core::*;

const A: usize = 0;
const B: usize = 1;
const C: usize = 2;
const X: usize = 0;
const Y: usize = 1;

/// 表中的 1～4：第 4 列由左到右相鄰的格子。
fn n(i: u8) -> Hex {
    at(i + 2, 4)
}

/// 表中兩兩相鄰的三格。
fn pqr() -> [Hex; 3] {
    [at(3, 4), at(4, 4), at(3, 5)]
}

/// 每個單位是（起點，路徑）。全部用偵察兵，移動力才夠。
fn run(red: &[(Hex, &[Hex])], blue: &[(Hex, &[Hex])]) -> [Vec<Hex>; 2] {
    let place = |s: &[(Hex, &[Hex])]| -> Vec<Placement> {
        s.iter().map(|(p, _)| unit(Kind::Recon, *p)).collect()
    };
    let orders = |s: &[(Hex, &[Hex])]| -> Vec<Order> {
        s.iter()
            .enumerate()
            .filter(|(_, (_, path))| !path.is_empty())
            .map(|(i, (_, path))| go(i as u16, path))
            .collect()
    };
    let mut g = game(open_field(), &place(red), &place(blue));
    let events = g.step([&orders(red), &orders(blue)]).unwrap();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::InvalidOrder { .. })),
        "衝突不該算成不合法命令：{events:?}"
    );
    Side::ALL.map(|s| g.units(s).iter().map(|u| u.pos).collect())
}

#[test]
fn m01_enemies_contest_empty_cell() {
    let [r, b] = run(&[(n(1), &[n(2)])], &[(n(3), &[n(2)])]);
    assert_eq!((r[A], b[X]), (n(1), n(3)));
}

#[test]
fn m02_friends_contest_empty_cell() {
    let [r, _] = run(&[(n(1), &[n(2)]), (n(3), &[n(2)])], &[]);
    assert_eq!((r[A], r[B]), (n(2), n(3)));
    let [r, _] = run(&[(n(3), &[n(2)]), (n(1), &[n(2)])], &[]);
    assert_eq!((r[A], r[B]), (n(2), n(1)), "看編號，不看位置");
}

#[test]
fn m03_numbers_do_not_win_a_contest() {
    let above = at(3, 3);
    let [r, b] = run(&[(n(1), &[n(2)]), (above, &[n(2)])], &[(n(3), &[n(2)])]);
    assert_eq!((r[A], r[B], b[X]), (n(1), above, n(3)));
}

#[test]
fn m04_nearer_unit_arrives_first() {
    let [r, b] = run(&[(n(1), &[n(2)])], &[(n(4), &[n(3), n(2)])]);
    assert_eq!((r[A], b[X]), (n(2), n(3)));
}

#[test]
fn m05_late_third_party_takes_the_contested_cell() {
    let [r, b] = run(
        &[(n(1), &[n(2)])],
        &[(n(3), &[n(2)]), (at(3, 2), &[at(3, 3), n(2)])],
    );
    assert_eq!((r[A], b[X], b[Y]), (n(1), n(3), n(2)));
}

#[test]
fn m06_enemies_cannot_swap() {
    let [r, b] = run(&[(n(1), &[n(2)])], &[(n(2), &[n(1)])]);
    assert_eq!((r[A], b[X]), (n(1), n(2)));
}

#[test]
fn m07_friends_can_swap() {
    let [r, _] = run(&[(n(1), &[n(2)]), (n(2), &[n(1)])], &[]);
    assert_eq!((r[A], r[B]), (n(2), n(1)));
}

#[test]
fn m08_head_on_with_one_gap() {
    let [r, b] = run(&[(n(1), &[n(2), n(3)])], &[(n(3), &[n(2), n(1)])]);
    assert_eq!((r[A], b[X]), (n(1), n(3)));
}

#[test]
fn m09_head_on_with_two_gaps() {
    let [r, b] = run(
        &[(n(1), &[n(2), n(3), n(4)])],
        &[(n(4), &[n(3), n(2), n(1)])],
    );
    assert_eq!((r[A], b[X]), (n(2), n(3)));
}

#[test]
fn m10_third_friend_breaks_a_swap() {
    let [r, _] = run(&[(n(3), &[n(2)]), (n(1), &[n(2)]), (n(2), &[n(1)])], &[]);
    assert_eq!((r[A], r[B], r[C]), (n(3), n(1), n(2)));
}

#[test]
fn m11_column_advances() {
    let [r, _] = run(&[(n(1), &[n(2)]), (n(2), &[n(3)]), (n(3), &[n(4)])], &[]);
    assert_eq!((r[A], r[B], r[C]), (n(2), n(3), n(4)));
}

#[test]
fn m12_blocked_head_stops_the_column() {
    let [r, b] = run(
        &[(n(1), &[n(2)]), (n(2), &[n(3)]), (n(3), &[n(4)])],
        &[(n(4), &[])],
    );
    assert_eq!((r[A], r[B], r[C], b[X]), (n(1), n(2), n(3), n(4)));
}

#[test]
fn m13_contested_head_stops_the_column() {
    let [r, b] = run(&[(n(1), &[n(2)]), (n(2), &[n(3)])], &[(n(4), &[n(3)])]);
    assert_eq!((r[A], r[B], b[X]), (n(1), n(2), n(4)));
}

#[test]
fn m14_friendly_rotation() {
    let [p, q, s] = pqr();
    let [r, _] = run(&[(p, &[q]), (q, &[s]), (s, &[p])], &[]);
    assert_eq!((r[A], r[B], r[C]), (q, s, p));
}

#[test]
fn m15_mixed_rotation() {
    let [p, q, s] = pqr();
    let [r, b] = run(&[(p, &[q]), (s, &[p])], &[(q, &[s])]);
    assert_eq!((r[A], r[B], b[X]), (q, p, s));
}

#[test]
fn m16_follow_a_leaving_friend() {
    let [r, _] = run(&[(n(1), &[n(2)]), (n(2), &[n(3)])], &[]);
    assert_eq!((r[A], r[B]), (n(2), n(3)));
}

#[test]
fn m17_follow_a_leaving_enemy() {
    let [r, b] = run(&[(n(1), &[n(2)])], &[(n(2), &[n(3)])]);
    assert_eq!((r[A], b[X]), (n(2), n(3)));
}

#[test]
fn m18_enemy_fails_to_leave() {
    let [r, b] = run(&[(n(1), &[n(2)]), (n(3), &[])], &[(n(2), &[n(3)])]);
    assert_eq!((r[A], r[B], b[X]), (n(1), n(3), n(2)));
}

#[test]
fn m19_pursuer_catches_a_stopped_enemy() {
    let [r, b] = run(&[(n(1), &[n(2), n(3)])], &[(n(2), &[n(3)])]);
    assert_eq!((r[A], b[X]), (n(2), n(3)));
}

#[test]
fn m20_enter_cell_of_an_enemy_killed_by_artillery() {
    let red = [
        unit(Kind::Recon, n(1)),
        unit(Kind::Artillery, at(3, 6)),
        unit(Kind::Artillery, at(4, 6)),
    ];
    let mut g = game(open_field(), &red, &[unit(Kind::Recon, n(2))]);
    // 藍方想逃走，但在移動前就已陣亡。
    g.step([
        &[go(0, &[n(2)]), hit(1, n(2)), hit(2, n(2))],
        &[go(0, &[n(3)])],
    ])
    .unwrap();
    assert!(!g.units(Side::Blue)[0].is_alive());
    assert_eq!(g.units(Side::Blue)[0].pos, n(2), "陣亡單位不移動");
    assert_eq!(g.units(Side::Red)[0].pos, n(2));
}

#[test]
fn m21_bump_into_unseen_enemy() {
    let [r, b] = run(&[(n(1), &[n(2), n(3)])], &[(n(3), &[])]);
    assert_eq!((r[A], b[X]), (n(2), n(3)));
}

#[test]
fn m22_cannot_pass_through_a_friend() {
    let [r, _] = run(&[(n(1), &[n(2), n(3)]), (n(2), &[])], &[]);
    assert_eq!((r[A], r[B]), (n(1), n(2)));
}

#[test]
fn blocked_unit_is_told() {
    let mut g = game(
        open_field(),
        &[unit(Kind::Recon, n(1))],
        &[unit(Kind::Recon, n(2))],
    );
    let events = g.step([&[go(0, &[n(2)])], &[]]).unwrap();
    assert!(g.observe(Side::Red).units[0].blocked);
    assert_eq!(
        events,
        [Event::Blocked {
            unit: UnitRef {
                side: Side::Red,
                id: 0
            },
            wanted: n(2)
        }]
    );
    g.step([&[], &[]]).unwrap();
    assert!(!g.observe(Side::Red).units[0].blocked, "只保留一回合");
}

/// 隨機的擁擠局面：不重疊、敵我不穿越、紅藍互換後結果也互換。
#[test]
fn random_crowds_keep_the_invariants() {
    let mut rng = Rng(1);
    for _ in 0..20_000 {
        let mut cells: Vec<Hex> = (3..8).flat_map(|c| (2..6).map(move |r| at(c, r))).collect();
        let count = 2 + rng.below(11) as usize;
        let mut forces: [Vec<Placement>; 2] = [vec![], vec![]];
        let mut orders: [Vec<Order>; 2] = [vec![], vec![]];
        for i in 0..count {
            let start = cells.swap_remove(rng.below(cells.len() as u64) as usize);
            let mut here = start;
            let path: Vec<Hex> = (0..rng.below(6))
                .map(|_| {
                    let (dq, dr) = DIRECTIONS[rng.below(6) as usize];
                    here = Hex {
                        q: here.q + dq,
                        r: here.r + dr,
                    };
                    here
                })
                .collect();
            let side = i % 2;
            orders[side].push(go(forces[side].len() as u16, &path));
            forces[side].push(unit(Kind::Recon, start));
        }
        let mut g = game(open_field(), &forces[0], &forces[1]);
        let events = g.step([&orders[0], &orders[1]]).unwrap();
        let ends = Side::ALL.map(|s| g.units(s).iter().map(|u| u.pos).collect::<Vec<_>>());

        let mut all = ends.concat();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count, "單位重疊");
        assert_no_enemy_swap(&forces, &events);

        let mut mirrored = game(open_field(), &forces[1], &forces[0]);
        mirrored.step([&orders[1], &orders[0]]).unwrap();
        let swapped = Side::ALL.map(|s| {
            mirrored
                .units(s.enemy())
                .iter()
                .map(|u| u.pos)
                .collect::<Vec<_>>()
        });
        assert_eq!(ends, swapped, "紅藍不對等");
    }
}

/// 由事件重建每一小步的位置，確認沒有敵我兩單位互換。
fn assert_no_enemy_swap(forces: &[Vec<Placement>; 2], events: &[Event]) {
    let track = |side: Side, id: usize| -> Vec<Hex> {
        let mut cells = vec![forces[side.index()][id].pos];
        for e in events {
            if let Event::Moved { unit, path, .. } = e
                && *unit
                    == (UnitRef {
                        side,
                        id: id as u16,
                    })
            {
                cells.extend(path);
            }
        }
        cells.resize(8, *cells.last().unwrap());
        cells
    };
    for r in 0..forces[0].len() {
        for b in 0..forces[1].len() {
            let (r, b) = (track(Side::Red, r), track(Side::Blue, b));
            for k in 1..8 {
                let swapped = r[k] != r[k - 1] && r[k] == b[k - 1] && b[k] == r[k - 1];
                assert!(!swapped, "敵我在第 {k} 小步互換");
            }
        }
    }
}
