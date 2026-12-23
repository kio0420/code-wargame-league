use bot_abi::Turn;
use game_core::{Hex, Kind, Order, Placement, Terrain, Unit};

use crate::{Info, Strategy, field::*, grid::*};

/// 烏龜：以總部為核心，守住附近的城市與要道，築工事固守，只打送上門的敵軍。
pub struct Turtle {
    /// 步兵與工兵的崗位，依重要性排列。
    posts: Vec<Hex>,
    /// 砲兵的位置，在總部背對敵方的一側。
    batteries: Vec<Hex>,
}

const FORCE: [Kind; 10] = [
    Kind::Engineer,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Infantry,
    Kind::Artillery,
    Kind::Artillery,
    Kind::Artillery,
    Kind::Engineer,
];

/// 總部以外駐守的城市數。
const OUTPOSTS: usize = 3;
/// 敵軍離總部這麼近時，外圍的單位也回防。
const ALARM: u32 = 6;

impl Strategy for Turtle {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        let to_enemy = |h: Hex| h.distance(info.enemy_home);
        let mut cities: Vec<Hex> = info.map.cities().to_vec();
        cities.retain(|&c| c != info.home && c.distance(info.home) < to_enemy(c));
        cities.sort_by_key(|&c| (c.distance(info.home), c));
        cities.truncate(OUTPOSTS);
        let mut ring: Vec<Hex> = neighbors(info.home)
            .filter(|&h| !matches!(info.map.terrain(h), None | Some(Terrain::River)))
            .collect();
        ring.sort_by_key(|&h| (to_enemy(h), h));
        let half = ring.len().div_ceil(2);

        let mut posts = vec![info.home];
        // 總部前方一格是必經的要道，優先於外圍城市。
        posts.extend(&ring[..1]);
        posts.extend(&cities);
        posts.extend(&ring[1..half]);
        let batteries = ring[half..].to_vec();
        (Turtle { posts, batteries }, deploy(info, &FORCE))
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut field = Field::new(info, turn);
        let (guns, others): (Vec<&Unit>, Vec<&Unit>) =
            turn.units.iter().partition(|u| u.kind == Kind::Artillery);
        // 陣亡後由編號較大的單位遞補，重要的崗位永遠有人。
        let mut jobs: Vec<(&Unit, Hex)> = others.into_iter().zip(self.stations()).collect();
        jobs.extend(guns.into_iter().zip(self.batteries.iter().copied()));
        jobs.sort_by_key(|(u, _)| (u.pos.distance(info.enemy_home), u.id));

        let intruder = turn
            .enemies
            .iter()
            .filter(|e| e.kind != Kind::Recon && e.pos.distance(info.home) <= ALARM)
            .min_by_key(|e| (e.pos.distance(info.home), e.pos));
        for (u, post) in jobs {
            field.begin(u);
            if field.attack(u) {
                continue;
            }
            let paths = field.paths(u);
            let outpost = post.distance(info.home) > 1;
            let goal = intruder.filter(|_| outpost).map_or(post, |e| e.pos);
            field.advance(u, &paths, goal);
        }
        field.finish()
    }
}

impl Turtle {
    /// 崗位不夠分時，多出來的單位也留在總部附近。
    fn stations(&self) -> impl Iterator<Item = Hex> {
        let last = self.posts[0];
        self.posts.iter().copied().chain(std::iter::repeat(last))
    }
}
