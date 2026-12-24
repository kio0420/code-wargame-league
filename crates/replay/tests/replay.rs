use game_core::*;
use replay::*;

const VALLEY: &str = include_str!("../../../maps/valley.txt");
const CROSSING: &str = include_str!("../../../maps/crossing.txt");

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n
    }
}

fn force(map: &Map, side: Side) -> Vec<Placement> {
    let zone = (0..map.height())
        .flat_map(|r| (0..map.width()).map(move |c| Hex::from_offset(c, r)))
        .filter(|h| h.distance(map.hq(side)) <= DEPLOY_RADIUS)
        .filter(|&h| map.terrain(h) != Some(Terrain::River));
    let kinds = Kind::ALL.into_iter().chain([Kind::Engineer, Kind::Recon]);
    kinds
        .zip(zone)
        .map(|(kind, pos)| Placement { kind, pos })
        .collect()
}

/// 一回合的雜亂命令：合法、不合法、重複、不存在的單位與超長路徑都有。
fn messy(game: &Game, side: Side, random: &mut Random) -> Vec<Order> {
    let mut orders = vec![];
    for u in game.units(side) {
        for _ in 0..[0, 1, 1, 1, 1, 1, 2, 3][random.below(8)] {
            let mut at = u.pos;
            let mut walk = |random: &mut Random| {
                let [dq, dr] = DIRECTIONS[random.below(6)].into();
                at = Hex {
                    q: at.q + dq,
                    r: at.r + dr,
                };
                // 紀錄中的座標來自指揮官，一律在 0 到 255 之間。
                Hex::from_offset(
                    (at.q + at.r.div_euclid(2)).clamp(0, 255) as u8,
                    at.r.clamp(0, 255) as u8,
                )
            };
            let steps = [1, 2, 3, 30, 0][random.below(5)];
            let command = match random.below(6) {
                0 => Command::Hold,
                1 => Command::Attack(walk(random)),
                2 => Command::Fortify,
                3 => Command::BuildBridge(walk(random)),
                _ => Command::Move((0..steps).map(|_| walk(random)).collect()),
            };
            orders.push(Order {
                unit: u.id,
                command,
            });
        }
    }
    for _ in 0..random.below(20) {
        orders.push(Order {
            unit: 7 + random.below(60_000) as u16,
            command: Command::Fortify,
        });
    }
    let n = orders.len().max(1);
    orders.rotate_left(random.below(n) % n);
    orders
}

/// 精簡命令不能改變任何結果：每回合的狀態與現有單位的事件都必須相同。
#[test]
fn tidying_never_changes_the_match() {
    let mut random = Random(9);
    let (mut duplicates, mut invalid) = (0, 0);
    for text in [VALLEY, CROSSING].into_iter().cycle().take(10) {
        let map = Map::parse(text).unwrap();
        let forces = Side::ALL.map(|s| force(&map, s));
        let seed = random.below(1 << 40) as u64;
        let mut game = Game::new(map.clone(), [&forces[0], &forces[1]], seed).unwrap();
        let (mut turns, mut hashes, mut events) = (vec![], vec![game.state_hash()], vec![]);
        while game.outcome().is_none() {
            let orders = Side::ALL.map(|s| messy(&game, s, &mut random));
            events.push(game.step([&orders[0], &orders[1]]).unwrap());
            hashes.push(game.state_hash());
            turns.push(orders);
        }
        let record = |turns: &[_], forfeits| {
            Replay::record(&map, seed, [&forces[0], &forces[1]], turns, forfeits)
        };
        let replay = record(&turns, [None, None]).unwrap();
        let file = replay.encode();
        assert_eq!(Replay::decode(&file).as_ref(), Ok(&replay));
        assert!(file.len() < 40_000, "{}", file.len());

        let playback = Replay::decode(&file).unwrap().verify(&map).unwrap();
        let replayed: Vec<u64> = playback.games.iter().map(Game::state_hash).collect();
        assert_eq!(replayed, hashes);
        for (original, replayed) in events.iter().zip(&playback.events) {
            // 對不存在或已陣亡的單位下令，可能會被捨去。
            let real = |e: &&Event| {
                !matches!(
                    e,
                    Event::InvalidOrder {
                        reason: InvalidReason::UnknownUnit,
                        ..
                    }
                )
            };
            let (original, replayed) = (original.iter().filter(real), replayed.iter().filter(real));
            let replayed: Vec<_> = replayed.collect();
            assert_eq!(original.collect::<Vec<_>>(), replayed);
            for e in replayed {
                if let Event::InvalidOrder { reason, .. } = e {
                    invalid += 1;
                    duplicates += usize::from(*reason == InvalidReason::DuplicateOrder);
                }
            }
        }

        // 中途失敗的場次。
        let short = &turns[..turns.len() / 2];
        assert_eq!(record(short, [None, None]).unwrap_err(), Mismatch::Ending);
        let lost = record(short, [None, Some(Reason::OutOfFuel)]).unwrap();
        let lost = Replay::decode(&lost.encode()).unwrap();
        assert_eq!(lost.verify(&map).unwrap().winner(), Some(Side::Red));
    }
    assert!(duplicates > 100 && invalid > 1000, "{duplicates} {invalid}");
}

fn sample() -> (Map, Replay) {
    let map = Map::parse(VALLEY).unwrap();
    let forces = Side::ALL.map(|s| force(&map, s));
    let mut game = Game::new(map.clone(), [&forces[0], &forces[1]], 5).unwrap();
    let mut random = Random(77);
    let mut turns = vec![];
    while game.outcome().is_none() {
        let orders = Side::ALL.map(|s| messy(&game, s, &mut random));
        game.step([&orders[0], &orders[1]]).unwrap();
        turns.push(orders);
    }
    let replay = Replay::record(&map, 5, [&forces[0], &forces[1]], &turns, [None, None]).unwrap();
    (map, replay)
}

#[test]
fn tampering_is_detected() {
    let (map, good) = sample();
    let check = |change: &dyn Fn(&mut Replay)| {
        let mut replay = good.clone();
        change(&mut replay);
        assert_ne!(id(&replay.encode()), id(&good.encode()));
        replay.verify(&map).err()
    };
    assert_eq!(check(&|r| r.seed += 1), Some(Mismatch::State(0)));
    assert_eq!(check(&|r| r.checks[3] ^= 1), Some(Mismatch::State(30)));
    assert_eq!(check(&|r| r.engine_version = 1), Some(Mismatch::Engine(1)));
    assert_eq!(check(&|r| r.map_hash ^= 1), Some(Mismatch::Map));
    assert_eq!(check(&|r| r.forces[0].clear()), Some(Mismatch::State(0)));
    let far = |r: &mut Replay| r.forces[0][0].pos = map.hq(Side::Blue);
    assert_eq!(check(&far), Some(Mismatch::Deployment));
    let lose = |r: &mut Replay| r.forfeits[0] = Some(Reason::Crashed);
    assert_eq!(check(&lose), Some(Mismatch::Ending));
    let other = Map::parse(CROSSING).unwrap();
    assert_eq!(good.verify(&other).err(), Some(Mismatch::Map));
}

/// 壞掉或惡意的檔案只會得到錯誤，而且能解碼的檔案只有一種寫法。
#[test]
fn damaged_files_are_refused_without_a_panic() {
    let (map, good) = sample();
    let file = good.encode();
    assert_eq!(Replay::decode(b""), Err(Error::NotAReplay));
    assert_eq!(
        Replay::decode(b"CWLR\x09"),
        Err(Error::UnsupportedVersion(9))
    );
    assert_eq!(
        Replay::decode(&vec![0; MAX_BYTES + 1]),
        Err(Error::TooLarge)
    );
    for end in (0..file.len()).step_by(37) {
        assert!(Replay::decode(&file[..end]).is_err());
    }
    let extra: Vec<u8> = file.iter().copied().chain([0]).collect();
    assert_eq!(Replay::decode(&extra), Err(Error::Damaged));

    let mut random = Random(3);
    let (mut decoded, mut refused) = (0, 0);
    for _ in 0..3000 {
        let mut bad = file.clone();
        let at = 5 + random.below(bad.len() - 5);
        bad[at] ^= 1 + random.below(255) as u8;
        match Replay::decode(&bad) {
            Ok(replay) => {
                decoded += 1;
                assert_eq!(replay.encode(), bad, "同一份內容有兩種寫法");
                if decoded % 20 == 0 {
                    let _ = replay.verify(&map);
                }
            }
            Err(_) => refused += 1,
        }
    }
    assert!(decoded > 100 && refused > 100, "{decoded} {refused}");
}

/// 改變格式會讓舊網址全部失效；真的要改時必須提升版本。
#[test]
fn the_format_is_stable() {
    let (_, replay) = sample();
    assert_eq!(id(&replay.encode()), "3536f302973ed1215db72134b798679c");
}
