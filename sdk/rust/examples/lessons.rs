//! 網頁五堂課的程式寫法。網頁直接顯示這個檔案的內容，所以範例一定能編譯。
//! 每段以 `// 第 N 課` 開頭。
#![allow(dead_code)]
use wargame_sdk::*;

fn main() {}

// 第 1 課
/// 走向最近的、還不屬於自己的城市。
fn take_nearest_city(field: &mut Field, info: &Info, turn: &Turn, unit: &Unit) {
    let paths = field.paths(unit);
    let nearest = turn
        .cities
        .iter()
        .filter(|c| c.owner != Some(info.me))
        .filter_map(|c| Some((paths.approach(c.pos)?.0, c.pos)))
        .min();
    if let Some((_, city)) = nearest {
        field.advance(unit, &paths, city);
    }
}

// 第 2 課
/// 集中火力：打這一擊之後，剩下生命最少的敵軍。
fn focus_fire(field: &mut Field, turn: &Turn, unit: &Unit) -> bool {
    let near = turn
        .enemies
        .iter()
        .filter(|e| e.pos.distance(unit.pos) <= unit.kind.range());
    let target = near.min_by_key(|e| e.hp.saturating_sub(field.hit(unit, e)));
    let Some(target) = target else { return false };
    field.give(unit, Command::Attack(target.pos));
    true
}

// 第 3 課
/// 假設敵軍會照上一回合的方向再走一次。
/// 上一回合的位置要自己記在指揮官的欄位裡。
fn guess_next(before: Hex, now: Hex) -> Hex {
    Hex {
        q: 2 * now.q - before.q,
        r: 2 * now.r - before.r,
    }
}

// 第 4 課
/// 這回合走得到的格子裡，站在哪裡能讓最多敵軍失去補給。
fn best_cut(field: &Field, turn: &Turn, unit: &Unit) -> Option<(usize, Hex)> {
    let cut = |cell: Hex| {
        let supply = field.enemy_supply(std::iter::once(cell));
        let hungry = |e: &&EnemyView| supply.get(e.pos) == Some(false);
        turn.enemies.iter().filter(hungry).count()
    };
    let cells = field.reach(unit);
    cells
        .reached()
        .map(|(cell, _)| (cut(cell), cell))
        .filter(|&(count, _)| count > 0)
        .max()
}

// 第 5 課
/// 己方影響力較強的地方才前進，否則原地築工事等友軍。
fn advance_together(field: &mut Field, info: &Info, unit: &Unit) {
    if field.own_influence().get(unit.pos) >= field.enemy_influence().get(unit.pos) {
        let paths = field.paths(unit);
        field.advance(unit, &paths, info.enemy_home);
    } else {
        field.dig_in(unit);
    }
}
