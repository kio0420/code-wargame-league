use bot_abi::Turn;
use game_core::{Command, Kind, Order, Placement, Terrain, Unit};

use crate::{Info, Strategy, field::*, grid::*};

/// 新兵：隨機但一定合法的部署與命令。
pub struct Recruit;

/// SplitMix64。種子由平台提供，所以同一場的結果固定。
struct Dice(u64);

impl Dice {
    fn roll(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % count.max(1) as u64) as usize
    }
}

impl Strategy for Recruit {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        let mut dice = Dice(info.seed);
        let mut cells = deploy_zone(info);
        let (mut left, mut force) = (info.budget, vec![]);
        while !cells.is_empty() {
            let affordable: Vec<Kind> =
                Kind::ALL.into_iter().filter(|k| k.cost() <= left).collect();
            if affordable.is_empty() {
                break;
            }
            let kind = affordable[dice.roll(affordable.len())];
            let pos = cells.remove(dice.roll(cells.len()));
            left -= kind.cost();
            force.push(Placement { kind, pos });
        }
        (Recruit, force)
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut dice = Dice(turn.seed);
        let mut field = Field::new(info, turn);
        for u in &turn.units {
            field.begin(u);
            let command = random_command(&mut dice, &field, u);
            field.give(u, command);
        }
        field.finish()
    }
}

fn random_command(dice: &mut Dice, field: &Field, u: &Unit) -> Command {
    let mut choices = vec![Command::Hold];
    if field.fort(u.pos) < u.kind.max_fort() && field.terrain(u.pos) != Terrain::River {
        choices.push(Command::Fortify);
    }
    let paths = field.reach(u);
    let ends: Vec<_> = paths.reached().filter(|&(h, _)| h != u.pos).collect();
    if !ends.is_empty() {
        let (end, _) = ends[dice.roll(ends.len())];
        choices.push(Command::Move(paths.to(end)));
    }
    let targets = field.turn.enemies.iter().map(|e| e.pos);
    choices.extend(
        targets
            .filter(|t| t.distance(u.pos) <= u.kind.range())
            .map(Command::Attack),
    );
    if u.kind == Kind::Engineer {
        let river = |h: &_| field.info.map.terrain(*h) == Some(Terrain::River);
        choices.extend(
            neighbors(u.pos)
                .filter(river)
                .filter(|&h| !field.bridge(h))
                .map(Command::BuildBridge),
        );
    }
    choices.swap_remove(dice.roll(choices.len()))
}
