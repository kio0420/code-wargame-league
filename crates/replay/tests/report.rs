use game_core::*;
use replay::*;

/// 用小地圖打幾回合，不受部署規則限制。
fn play(map: &str, forces: [&[(Kind, u8, u8)]; 2], turns: &[[Vec<Order>; 2]]) -> Playback {
    let map = Map::parse(map).unwrap();
    let forces = forces.map(|f| -> Vec<Placement> {
        f.iter()
            .map(|&(kind, c, r)| Placement {
                kind,
                pos: Hex::from_offset(c, r),
            })
            .collect()
    });
    let mut game = Game::scenario(map, [&forces[0], &forces[1]], 1).unwrap();
    let (mut games, mut events) = (vec![game.clone()], vec![]);
    for [red, blue] in turns {
        events.push(game.step([red, blue]).unwrap());
        games.push(game.clone());
    }
    Playback {
        games,
        events,
        forfeits: [None, Some(Reason::OutOfFuel)],
    }
}

fn order(unit: u16, command: Command) -> Order {
    Order { unit, command }
}

fn go(c: u8, r: u8) -> Command {
    Command::Move(vec![Hex::from_offset(c, r)])
}

const ROAD: &str = "\
R = = = = = = = B
~ ~ ~ ~ ~ ~ . . ~";

/// SPEC 7.3 的例子：偵察兵切斷道路，讓後方單位失去補給。它自己也深入敵後而斷了補給。
#[test]
fn the_report_names_who_cut_the_supply() {
    let red = [(Kind::Armor, 7, 0), (Kind::Infantry, 7, 1)];
    let blue = [(Kind::Infantry, 8, 0), (Kind::Recon, 6, 1)];
    let p = play(
        ROAD,
        [&red, &blue],
        &[[vec![], vec![order(1, go(6, 0))]], [vec![], vec![]]],
    );
    let report = Report::new(&p);
    assert_eq!(report.advantage, [100, -5, -5]);
    assert_eq!(report.moments.len(), 1);
    assert_eq!((report.moments[0].from, report.moments[0].to), (0, 1));
    assert_eq!(
        report.moments[0].text,
        "第 1 回合，藍軍偵察兵切斷東北側道路，紅軍 2 個單位失去補給。\
         紅軍戰力下降 50%。這是本場最大的優勢變化。"
    );
    assert_eq!(report.headline, "第 3 回合，藍軍的程式用完運算量，判負。");
}

#[test]
fn diagnosis_counts_mistakes_losses_and_places() {
    let red = [(Kind::Artillery, 2, 0), (Kind::Artillery, 1, 0)];
    let blue = [(Kind::Recon, 4, 0)];
    let shoot = |id| order(id, Command::Attack(Hex::from_offset(4, 0)));
    let turn = || {
        [
            vec![shoot(0), shoot(1), order(9, Command::Fortify)],
            vec![order(0, go(0, 0))],
        ]
    };
    let p = play(ROAD, [&red, &blue], &[turn(), turn(), turn(), turn()]);
    let red = Diagnosis::new(&p, Side::Red);
    let blue = Diagnosis::new(&p, Side::Blue);
    assert_eq!(
        red.lines(true)[0],
        "不合法命令：單位不存在或已陣亡 4 次，第 1、2、3、4 回合"
    );
    assert_eq!(red.lines(true)[1], "沒有損失單位");
    let lines = blue.lines(true);
    assert!(lines[0].starts_with("不合法命令："), "{lines:?}");
    assert_eq!(
        lines[lines.len() - 3..],
        ["損失 1 個單位", "敗給：砲兵 1", "陣亡地點：道路 1"]
    );

    let mut sum = red.clone();
    sum.add(&red);
    assert_eq!(sum.lines(false)[0], "不合法命令：單位不存在或已陣亡 8 次");
}

/// 部署失敗時沒有任何回合，也要有戰報。
#[test]
fn a_match_without_turns_still_has_a_report() {
    let mut p = play(ROAD, [&[], &[]], &[]);
    p.forfeits = [Some(Reason::BadDeployment), None];
    let report = Report::new(&p);
    assert_eq!(report.headline, "部署時，紅軍的程式部署不合規則，判負。");
    assert!(report.moments.is_empty());
}
