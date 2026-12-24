//! 把 SDK 每個工具的結果濃縮成「命令」。AssemblyScript 版做同樣的事，
//! 兩者的對戰紀錄必須完全相同。這些命令大多不合法，只用來傳遞數值。
use wargame_sdk::*;

struct Conformance;

struct Digest(u32);

impl Digest {
    fn add(&mut self, value: u32) {
        self.0 = (self.0 ^ value).wrapping_mul(16_777_619).rotate_left(5);
    }

    fn grid(&mut self, grid: impl Iterator<Item = (Hex, u32)>) {
        for (h, v) in grid {
            self.cell(h);
            self.add(v);
        }
    }

    fn cell(&mut self, h: Hex) {
        self.add((h.q + h.r / 2) as u32);
        self.add(h.r as u32);
    }

    /// 每個位元組換成一個地圖內的格子編號，當成路徑傳出。
    fn command(&self, map: &Map) -> Command {
        let width = u32::from(map.width());
        let size = width * u32::from(map.height());
        let cell = |b: u8| {
            let i = u32::from(b) % size;
            Hex::from_offset((i % width) as u8, (i / width) as u8)
        };
        Command::Move(self.0.to_le_bytes().map(cell).to_vec())
    }
}

const FORCE: [Kind; 9] = [
    Kind::Infantry,
    Kind::Armor,
    Kind::Artillery,
    Kind::Recon,
    Kind::Engineer,
    Kind::Armor,
    Kind::Infantry,
    Kind::Recon,
    Kind::Infantry,
];

impl Strategy for Conformance {
    fn deploy(info: &Info) -> (Self, Vec<Placement>) {
        (Conformance, deploy(info, &FORCE))
    }

    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order> {
        let mut field = Field::new(info, turn);
        let mut digests = vec![];
        let mut digest = |f: &mut dyn FnMut(&mut Digest)| {
            let mut d = Digest(2_166_136_261);
            f(&mut d);
            digests.push(d);
        };
        digest(&mut |d| {
            d.add(turn.turn.into());
            d.add(turn.seed as u32);
            d.add((turn.seed >> 32) as u32);
            d.add(info.seed as u32);
            d.add(turn.own_score);
            d.add(turn.enemy_score);
            for c in &turn.cities {
                d.cell(c.pos);
                d.add(c.owner.map_or(0, |s| if s == info.me { 1 } else { 2 }));
                d.add(c.visible.into());
            }
            for w in &turn.works {
                d.cell(w.pos);
                d.add(w.works.fort.into());
                d.add(w.works.bridge.into());
            }
        });
        digest(&mut |d| d.grid(field.visible().iter().map(|(h, v)| (h, v.into()))));
        digest(&mut |d| d.grid(field.own_supply().iter().map(|(h, v)| (h, v.into()))));
        digest(&mut |d| {
            let blockers = turn.units.iter().map(|u| u.pos);
            d.grid(
                field
                    .enemy_supply(blockers)
                    .iter()
                    .map(|(h, v)| (h, v.into())),
            );
        });
        digest(&mut |d| d.grid(field.own_influence().iter()));
        digest(&mut |d| d.grid(field.enemy_influence().iter()));
        digest(&mut |d| {
            // 每回合輪流檢查一半的單位，運算量才不會超過上限。
            for u in turn.units.iter().skip(turn.turn as usize & 1).step_by(2) {
                let paths = field.paths(u);
                d.grid(paths.reached());
                if let Some((cost, end)) = paths.approach(info.enemy_home) {
                    d.add(cost);
                    paths.to(end).into_iter().for_each(|h| d.cell(h));
                }
                for e in &turn.enemies {
                    d.add(field.hit(u, e));
                }
            }
        });

        // 前七個單位傳出數值，其餘照一般方式行動，讓局面有變化。
        for u in front_first(turn, info.enemy_home) {
            field.begin(u);
            if turn.turn.is_multiple_of(4)
                && let Some(d) = digests.get(u.id as usize)
            {
                field.give(u, d.command(&info.map));
            } else if let Some(river) = river(&field, u) {
                field.give(u, Command::BuildBridge(river));
            } else if !field.attack(u) {
                let paths = field.paths(u);
                field.advance(u, &paths, info.enemy_home);
            }
        }
        field.finish()
    }
}

/// 工兵旁邊還沒有橋的河。
fn river(field: &Field, u: &Unit) -> Option<Hex> {
    let map = &field.info.map;
    neighbors(u.pos).into_iter().find(|&h| {
        u.kind == Kind::Engineer && map.terrain(h) == Some(Terrain::River) && !field.bridge(h)
    })
}

commander!(Conformance);
