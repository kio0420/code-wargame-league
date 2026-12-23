//! 一場寫死命令的小型對戰，逐回合印出地圖與事件。
//!
//! 執行：`cargo run --example skirmish`

use game_core::*;

fn at(col: u8, row: u8) -> Hex {
    Hex::from_offset(col, row)
}

fn go(unit: u16, path: &[(u8, u8)]) -> Order {
    let path = path.iter().map(|&(c, r)| at(c, r)).collect();
    Order {
        unit,
        command: Command::Move(path),
    }
}

fn hit(unit: u16, (col, row): (u8, u8)) -> Order {
    Order {
        unit,
        command: Command::Attack(at(col, row)),
    }
}

fn cell(h: Hex) -> String {
    format!("({},{})", h.q + h.r / 2, h.r)
}

fn side_name(side: Side) -> &'static str {
    ["紅軍", "藍軍"][side.index()]
}

fn kind_name(kind: Kind) -> &'static str {
    ["步兵", "裝甲", "砲兵", "偵察", "工兵"][kind as usize]
}

fn label(game: &Game, u: UnitRef) -> String {
    let kind = game.units(u.side)[usize::from(u.id)].kind;
    let mark = ["R", "b"][u.side.index()];
    format!("{mark}{} {}", u.id, kind_name(kind))
}

fn draw(game: &Game) {
    let map = game.map();
    let columns: String = (0..map.width()).map(|c| format!("{c:<4}")).collect();
    println!("     {}", columns.trim_end());
    for row in 0..map.height() {
        let mut line = format!("{row:>2}   {}", if row % 2 == 1 { "  " } else { "" });
        for col in 0..map.width() {
            let here = at(col, row);
            let unit = Side::ALL.into_iter().find_map(|s| {
                let u = game.living(s).find(|u| u.pos == here)?;
                Some(format!("{}{}", ["R", "b"][s.index()], u.id))
            });
            let ground = match map.terrain(here).unwrap() {
                Terrain::Plain => ".",
                Terrain::Forest => "f",
                Terrain::Mountain => "^",
                Terrain::River => "~",
                Terrain::Road => "=",
                Terrain::City if here == map.hq(Side::Red) => "HR",
                Terrain::City if here == map.hq(Side::Blue) => "HB",
                Terrain::City => "C",
            };
            line += &format!("{:<4}", unit.as_deref().unwrap_or(ground));
        }
        println!("{}", line.trim_end());
    }
}

fn describe(game: &Game, event: &Event) -> String {
    match event {
        Event::InvalidOrder { unit, reason } => {
            format!("{} 命令不合法：{reason:?}", label(game, *unit))
        }
        Event::Damaged {
            attacker,
            target,
            amount,
        } => format!(
            "{} 攻擊 {}，傷害 {amount}",
            label(game, *attacker),
            label(game, *target)
        ),
        Event::Missed { attacker, at } => {
            format!("{} 攻擊 {}，落空", label(game, *attacker), cell(*at))
        }
        Event::Destroyed { unit, at } => {
            format!("{} 在 {} 被殲滅", label(game, *unit), cell(*at))
        }
        Event::Moved { unit, from, path } => {
            let steps: Vec<String> = path.iter().map(|&h| cell(h)).collect();
            format!(
                "{} {} → {}",
                label(game, *unit),
                cell(*from),
                steps.join(" → ")
            )
        }
        Event::Blocked { unit, wanted } => {
            format!("{} 想進入 {}，被擋下", label(game, *unit), cell(*wanted))
        }
        Event::CityCaptured { city, by } => {
            format!("{} 占領城市 {}", side_name(*by), cell(*city))
        }
        Event::GameEnded(Outcome::Headquarters(s)) => {
            format!("{} 守住敵方總部，立即獲勝", side_name(*s))
        }
        Event::GameEnded(Outcome::Score(s)) => format!("{} 以分數獲勝", side_name(*s)),
        Event::GameEnded(Outcome::Draw) => "平手".to_string(),
    }
}

fn status(game: &Game) {
    for side in Side::ALL {
        let units: Vec<String> = game
            .living(side)
            .map(|u| format!("{} {}", label(game, UnitRef { side, id: u.id }), u.hp))
            .collect();
        println!(
            "{} {} 分｜{}",
            side_name(side),
            game.scores()[side.index()],
            units.join("、")
        );
    }
}

fn main() {
    let map = Map::parse(include_str!("../../../maps/skirmish.txt")).expect("內附地圖有效");
    let unit = |kind, (c, r)| Placement {
        kind,
        pos: at(c, r),
    };
    let red = [
        unit(Kind::Armor, (3, 1)),
        unit(Kind::Infantry, (2, 1)),
        unit(Kind::Artillery, (2, 2)),
    ];
    let blue = [
        unit(Kind::Infantry, (4, 4)),
        unit(Kind::Recon, (6, 2)),
        unit(Kind::Infantry, (5, 4)),
    ];
    let mut game = Game::new(map, [&red, &blue], 38).expect("部署有效");

    let script: [[Vec<Order>; 2]; 7] = [
        // 裝甲先到城市 (4,2)，偵察晚一步被擋下。
        [
            vec![go(0, &[(4, 2)]), go(1, &[(3, 1)]), go(2, &[(3, 2)])],
            vec![go(0, &[(3, 3)]), go(1, &[(5, 2), (4, 2)])],
        ],
        // 偵察繞後，裝甲的近戰落空；砲兵在移動前開火。
        [
            vec![hit(0, (5, 2)), hit(2, (3, 3))],
            vec![hit(0, (3, 2)), go(1, &[(5, 1), (4, 1)])],
        ],
        // 裝甲與步兵夾擊偵察。
        [
            vec![hit(0, (4, 1)), hit(1, (4, 1)), hit(2, (3, 3))],
            vec![hit(0, (3, 2)), go(2, &[(4, 4), (4, 3)])],
        ],
        // 紅軍步兵從側翼繞向總部。
        [
            vec![
                hit(0, (4, 3)),
                go(1, &[(4, 1), (5, 1), (5, 2)]),
                hit(2, (3, 3)),
            ],
            vec![hit(0, (3, 2)), hit(2, (4, 2))],
        ],
        // 雙方在第 2 小步搶 (5,4)，都進不去。
        [
            vec![
                hit(0, (4, 3)),
                go(1, &[(5, 3), (5, 4), (6, 4)]),
                hit(2, (3, 3)),
            ],
            vec![hit(0, (3, 2)), go(2, &[(4, 4), (5, 4), (6, 4)])],
        ],
        // 紅軍步兵離總部較近，先到。
        [
            vec![go(0, &[(4, 3)]), go(1, &[(6, 4)])],
            vec![go(2, &[(5, 4), (6, 4)])],
        ],
        // 藍軍反擊，但來不及奪回。
        [vec![hit(0, (5, 4))], vec![hit(2, (6, 4))]],
    ];

    println!("圖例：. 平原　f 森林　^ 山地　= 道路　C 城市　HR/HB 總部　R0 紅軍　b0 藍軍");
    println!("座標是（欄,列），奇數列右移半格。\n\n開局");
    draw(&game);
    status(&game);
    for [red, blue] in &script {
        let events = game.step([red, blue]).expect("對戰尚未結束");
        println!("\n第 {} 回合", game.turns_played());
        for event in &events {
            println!("  {}", describe(&game, event));
        }
        draw(&game);
        status(&game);
    }
    println!("\n最終狀態雜湊 {:016x}", game.state_hash());
}
