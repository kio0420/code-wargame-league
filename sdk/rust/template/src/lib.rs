//! 我的指揮官。改完後在聯賽資料夾執行 `cargo wargame build <名字>`。
use wargame_sdk::*;

/// 需要記住的事可以放在這裡，整場都會保留。
struct MyBot;

/// 兵種清單，總花費不能超過 1200。第一個單位會放在總部。
/// 可以試試：多一點裝甲、加入砲兵，或全部都是步兵。
const FORCE: [Kind; 9] = [
    Kind::Infantry,
    Kind::Armor,
    Kind::Armor,
    Kind::Recon,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Artillery,
    Kind::Infantry,
    Kind::Infantry,
];

impl Strategy for MyBot {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        (MyBot, deploy(info, &FORCE))
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut field = Field::new(info, turn);
        let mut claimed: Vec<Hex> = vec![];
        for unit in front_first(turn, info.enemy_home) {
            field.begin(unit);
            // 射程內有敵軍就打。
            if field.attack(unit) {
                continue;
            }
            let paths = field.paths(unit);
            // 0 號單位守總部，其他人去最近的、還沒有人負責的城市；都有人了就進攻總部。
            let goal = if unit.id == 0 {
                info.home
            } else {
                turn.cities
                    .iter()
                    .filter(|c| c.owner != Some(info.me) && !claimed.contains(&c.pos))
                    .filter_map(|c| Some((paths.approach(c.pos)?.0, c.pos)))
                    .min()
                    .map_or(info.enemy_home, |(_, city)| city)
            };
            claimed.push(goal);
            field.advance(unit, &paths, goal);
        }
        field.finish()
    }
}

commander!(MyBot);
