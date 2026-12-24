#![allow(dead_code)]
use game_core::*;

pub fn at(col: u8, row: u8) -> Hex {
    Hex::from_offset(col, row)
}

pub fn unit(kind: Kind, pos: Hex) -> Placement {
    Placement { kind, pos }
}

pub fn order(unit: u16, command: Command) -> Order {
    Order { unit, command }
}

pub fn go(unit: u16, path: &[Hex]) -> Order {
    order(unit, Command::Move(path.to_vec()))
}

pub fn hit(unit: u16, target: Hex) -> Order {
    order(unit, Command::Attack(target))
}

/// 12 × 8 的平原，總部放在角落以免干擾。
pub fn open_field() -> Map {
    let mut text = String::new();
    for row in 0..8 {
        for col in 0..12 {
            text.push(match (col, row) {
                (0, 0) => 'R',
                (11, 7) => 'B',
                _ => '.',
            });
        }
        text.push('\n');
    }
    Map::parse(&text).unwrap()
}

pub fn game(map: Map, red: &[Placement], blue: &[Placement]) -> Game {
    Game::scenario(map, [red, blue], 7).unwrap()
}

/// 測試用的小型亂數，避免引入外部套件。
pub struct Rng(pub u64);

impl Rng {
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) * n) >> 31
    }
}

/// 產生隨機命令，刻意混入不合法的命令。
pub fn random_orders(game: &Game, side: Side, rng: &mut Rng) -> Vec<Order> {
    let mut orders = Vec::new();
    for u in game.living(side) {
        let mut next = |from: Hex| {
            let (dq, dr) = DIRECTIONS[rng.below(6) as usize];
            Hex {
                q: from.q + dq,
                r: from.r + dr,
            }
        };
        let first = next(u.pos);
        let second = next(first);
        let command = match rng.below(10) {
            0 => Command::Hold,
            8 => Command::Fortify,
            9 => Command::BuildBridge(first),
            1..=3 => {
                // 有目標就攻擊，否則亂打。
                let target = game
                    .living(side.enemy())
                    .find(|e| e.pos.distance(u.pos) <= u.kind.range());
                Command::Attack(target.map_or(first, |e| e.pos))
            }
            4 => Command::Move(vec![first]),
            _ => Command::Move(vec![first, second]),
        };
        orders.push(order(u.id, command));
    }
    orders
}
