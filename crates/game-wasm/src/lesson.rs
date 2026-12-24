//! 教學的五堂課：小地圖、固定的藍軍行動與過關條件。說明文字在 `apps/web/src/lessons.tsx`。
use game_core::*;

pub struct Lesson {
    pub map: &'static str,
    red: &'static [(Kind, u8, u8)],
    blue: &'static [(Kind, u8, u8)],
    /// 必須在幾回合內過關。
    pub turns: u32,
    goal: fn(&Game) -> bool,
    script: fn(&Game) -> Vec<Order>,
}

const LESSONS: [Lesson; 5] = [
    // 1. 移動與占城
    Lesson {
        map: "\
. . . . . . f . . .
 . = = = = = C . . .
R = . ^ ^ . . . . .
 . f . ^ ^ . . . . .
. . = = = = = C . .
 . . . . . . . . . B",
        red: &[(Kind::Infantry, 0, 1), (Kind::Armor, 0, 3)],
        blue: &[],
        turns: 5,
        goal: |g| {
            let mut cities = g
                .map()
                .cities()
                .iter()
                .filter(|&&c| c != g.map().hq(Side::Blue));
            cities.all(|&c| g.city_owner(c) == Some(Side::Red))
        },
        script: |_| vec![],
    },
    // 2. 攻擊與地形
    Lesson {
        map: "\
. . . . ^ . . . .
 . . . . . f . . .
R = = = . f f . .
 . . . . . f . . .
. . . . . . . . B
 . . . . . . . . .",
        red: &[
            (Kind::Artillery, 2, 2),
            (Kind::Armor, 2, 1),
            (Kind::Infantry, 2, 3),
        ],
        blue: &[(Kind::Infantry, 5, 2)],
        turns: 4,
        goal: |g| g.living(Side::Blue).next().is_none(),
        script: hold,
    },
    // 3. 猜對手下一步
    Lesson {
        map: "\
. . . . . . . . . . . B
 . . . . . . . . . . . .
= = = = = = = = = = = =
 . . . . . . . . . . . .
R . . . . . . . . . . .
 . . . . . . . . . . . .",
        red: &[
            (Kind::Armor, 4, 1),
            (Kind::Infantry, 4, 3),
            (Kind::Recon, 6, 0),
        ],
        blue: &[(Kind::Artillery, 10, 2)],
        turns: 5,
        goal: |g| g.living(Side::Blue).next().is_none(),
        script: convoy,
    },
    // 4. 架橋與補給
    Lesson {
        map: "\
. . . . ~ . . ~ . . .
 . . . . ~ . . ~ . . .
R = = . ~ . . = = = B
 . . . . ~ . . ~ . . .
. . . . ~ . . ~ . . .
 . . . . ~ . . ~ . . .",
        red: &[(Kind::Engineer, 3, 4), (Kind::Recon, 3, 5)],
        blue: &[(Kind::Infantry, 5, 1), (Kind::Infantry, 5, 2)],
        turns: 6,
        goal: |g| g.living(Side::Blue).all(|u| u.cut_turns >= WEAKENED_AFTER),
        script: hold,
    },
    // 5. 迷霧與總部
    Lesson {
        map: "\
. . . . . . . f . . . .
 . . . . . . f f . . . .
. . . . . . . . . . . .
 R = = = = = = = = = . .
. . . . . . . . . = = B
 . . . f f . . ^ . . . .
. . . . f . . ^ . . . .
 . . . . . . . . . . . .",
        red: &[
            (Kind::Recon, 1, 3),
            (Kind::Armor, 0, 2),
            (Kind::Infantry, 1, 2),
            (Kind::Infantry, 1, 4),
            (Kind::Artillery, 0, 3),
        ],
        blue: &[(Kind::Infantry, 11, 4), (Kind::Infantry, 7, 1)],
        turns: 15,
        goal: |g| g.outcome() == Some(Outcome::Headquarters(Side::Red)),
        script: hold,
    },
];

impl Lesson {
    /// 編號從 1 開始。
    pub fn get(number: usize) -> Option<&'static Lesson> {
        LESSONS.get(number.checked_sub(1)?)
    }

    pub fn start(&self) -> Result<Game, String> {
        let map = Map::parse(self.map).map_err(|e| format!("教學地圖有誤：{e:?}"))?;
        let [red, blue] = [self.red, self.blue].map(|units| -> Vec<Placement> {
            let place = |&(kind, c, r): &(Kind, u8, u8)| Placement {
                kind,
                pos: Hex::from_offset(c, r),
            };
            units.iter().map(place).collect()
        });
        Game::scenario(map, [&red, &blue], 1).map_err(|e| format!("教學部署有誤：{e:?}"))
    }

    pub fn blue_orders(&self, game: &Game) -> Vec<Order> {
        (self.script)(game)
    }

    /// `Some(true)` 是過關，`Some(false)` 是失敗，`None` 是還在進行。
    pub fn result(&self, game: &Game) -> Option<bool> {
        if (self.goal)(game) || game.outcome() == Some(Outcome::Headquarters(Side::Red)) {
            return Some(true);
        }
        let over = game.turns_played() >= self.turns
            || game.outcome().is_some()
            || game.living(Side::Red).next().is_none();
        over.then_some(false)
    }
}

/// 原地不動，只打射程內生命最少的紅軍。
fn hold(game: &Game) -> Vec<Order> {
    game.living(Side::Blue)
        .filter_map(|u| {
            let near = game
                .living(Side::Red)
                .filter(|e| e.pos.distance(u.pos) <= u.kind.range());
            let target = near.min_by_key(|e| (e.hp, e.id))?;
            Some(Order {
                unit: u.id,
                command: Command::Attack(target.pos),
            })
        })
        .collect()
}

/// 沿著道路往左，每回合兩格。
fn convoy(game: &Game) -> Vec<Order> {
    let go = |u: &Unit| {
        let path = (1..=2)
            .map(|n| Hex {
                q: u.pos.q - n,
                r: u.pos.r,
            })
            .filter(|&h| game.map().terrain(h).is_some())
            .collect();
        Order {
            unit: u.id,
            command: Command::Move(path),
        }
    };
    game.living(Side::Blue).map(go).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice;

    fn to(unit: u16, cells: &[(u8, u8)]) -> Order {
        let path = cells.iter().map(|&(c, r)| Hex::from_offset(c, r)).collect();
        Order {
            unit,
            command: Command::Move(path),
        }
    }

    fn hit(unit: u16, c: u8, r: u8) -> Order {
        Order {
            unit,
            command: Command::Attack(Hex::from_offset(c, r)),
        }
    }

    /// 照順序下令，回傳過關結果與回合數。
    fn play(number: usize, mut red: impl FnMut(&Game) -> Vec<Order>) -> (bool, u32) {
        let lesson = Lesson::get(number).unwrap();
        let mut game = lesson.start().unwrap();
        loop {
            assert_eq!(
                lesson.result(&game).filter(|_| game.turns_played() == 0),
                None
            );
            let red = red(&game);
            let events = game.step([&red, &lesson.blue_orders(&game)]).unwrap();
            let invalid = |e: &&Event| matches!(e, Event::InvalidOrder { .. });
            assert_eq!(events.iter().find(invalid), None, "第 {number} 課");
            if let Some(won) = lesson.result(&game) {
                return (won, game.turns_played());
            }
        }
    }

    fn script(turns: Vec<Vec<Order>>) -> impl FnMut(&Game) -> Vec<Order> {
        let mut turns = turns.into_iter();
        move |_| turns.next().unwrap_or_default()
    }

    /// 每一課都過得了關，照說明做不會卡住。
    #[test]
    fn every_lesson_can_be_won() {
        let one = script(vec![
            vec![
                to(0, &[(1, 1), (2, 1), (3, 1)]),
                to(1, &[(0, 4), (1, 4), (2, 4), (3, 4)]),
            ],
            vec![
                to(0, &[(4, 1), (5, 1), (6, 1)]),
                to(1, &[(4, 4), (5, 4), (6, 4), (7, 4)]),
            ],
        ]);
        assert_eq!(play(1, one), (true, 2));
        let two = script(vec![
            vec![
                hit(0, 5, 2),
                to(1, &[(3, 1), (4, 1)]),
                to(2, &[(3, 3), (4, 3)]),
            ],
            vec![hit(0, 5, 2), hit(1, 5, 2), hit(2, 5, 2)],
            vec![hit(0, 5, 2), hit(1, 5, 2), hit(2, 5, 2)],
        ]);
        assert!(play(2, two).0);
        let three = script(vec![vec![], vec![], vec![hit(0, 4, 2), hit(1, 4, 2)]]);
        assert_eq!(play(3, three), (true, 3));
        let bridge = Order {
            unit: 0,
            command: Command::BuildBridge(Hex::from_offset(4, 4)),
        };
        let four = script(vec![
            vec![bridge],
            vec![to(1, &[(4, 4), (5, 4), (6, 4), (6, 3), (7, 2)])],
        ]);
        assert_eq!(play(4, four), (true, 3));
        let five = |g: &Game| practice::orders(g.map(), Side::Red, &g.observe(Side::Red));
        assert!(play(5, five).0);
    }

    #[test]
    fn doing_nothing_fails_every_lesson() {
        for number in 1..=LESSONS.len() {
            let turns = Lesson::get(number).unwrap().turns;
            assert_eq!(play(number, |_| vec![]), (false, turns), "第 {number} 課");
        }
        assert!(Lesson::get(0).is_none() && Lesson::get(6).is_none());
    }
}
