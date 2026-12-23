use bot_abi::*;
use game_core::*;

fn at(c: u8, r: u8) -> Hex {
    Hex::from_offset(c, r)
}

fn sample_orders() -> Vec<Order> {
    let o = |unit, command| Order { unit, command };
    vec![
        o(0, Command::Hold),
        o(1, Command::Move(vec![at(3, 4), at(4, 4)])),
        o(2, Command::Attack(at(5, 6))),
        o(3, Command::Fortify),
        o(258, Command::BuildBridge(at(7, 8))),
    ]
}

/// 固定的位元組，讓其他語言的 SDK 可以對照。改變它就必須提升 ABI_VERSION。
#[test]
fn bytes_match_the_documented_examples() {
    #[rustfmt::skip]
    let orders = [
        b'C', b'W', b'L', 1, 4, 0, 0, 0,
        5, 0,
        0, 0, 0,
        1, 0, 1, 2, 3, 4, 4, 4,
        2, 0, 2, 5, 6,
        3, 0, 3,
        2, 1, 4, 7, 8,
    ];
    assert_eq!(encode_orders(&sample_orders()), orders);
    assert_eq!(decode_orders(&orders).unwrap(), sample_orders());

    let force = [
        Placement {
            kind: Kind::Infantry,
            pos: at(1, 6),
        },
        Placement {
            kind: Kind::Engineer,
            pos: at(2, 5),
        },
    ];
    #[rustfmt::skip]
    let bytes = [b'C', b'W', b'L', 1, 2, 0, 0, 0, 2, 0, 0, 1, 6, 4, 2, 5];
    assert_eq!(encode_force(&force), bytes);
    assert_eq!(decode_force(&bytes).unwrap(), force);

    let map = Map::parse("R ~ f\n = ^ B").unwrap();
    #[rustfmt::skip]
    let bytes = [
        b'C', b'W', b'L', 1, 1, 0, 0, 0,
        2, 0, 0, 0,             // 規則版本
        1, 3,                   // 藍方、部署半徑
        120, 0,                 // 回合上限
        0xB0, 4, 0, 0,          // 預算 1200
        8, 7, 6, 5, 4, 3, 2, 1, // 種子
        2, 1, 0, 0,             // 己方、敵方總部
        3, 2,                   // 地圖大小
        5, 3, 1, 4, 2, 5,
    ];
    let init = Init::new(&map, Side::Blue, 0x0102_0304_0506_0708);
    assert_eq!(init.encode(), bytes);
    assert_eq!(Init::decode(&bytes).unwrap(), init);
}

#[test]
fn turns_round_trip_from_both_sides() {
    let map = Map::parse(include_str!("../../../maps/bridgehead.txt")).unwrap();
    let place = |kind, pos| Placement { kind, pos };
    let red = [
        place(Kind::Engineer, at(2, 1)),
        place(Kind::Armor, at(1, 1)),
    ];
    let blue = [place(Kind::Recon, at(4, 1))];
    let mut game = Game::scenario(map, [&red, &blue], 1).unwrap();
    let bridge = Order {
        unit: 0,
        command: Command::BuildBridge(at(3, 1)),
    };
    let bump = Order {
        unit: 1,
        command: Command::Move(vec![at(2, 1)]),
    };
    game.step([&[bridge, bump], &[]]).unwrap();
    for side in Side::ALL {
        let turn = Turn::new(&game.observe(side), side, 9);
        assert_eq!((turn.works.len(), turn.enemies.is_empty()), (1, false));
        let bytes = turn.encode(side);
        assert_eq!(Turn::decode(&bytes, side).unwrap(), turn);
        // 己方總部對雙方都編成 1。
        let own = turn.cities.iter().filter(|c| c.owner == Some(side)).count();
        assert_eq!(own, 1);
    }
}

#[test]
fn malformed_output_is_rejected() {
    use DecodeError::*;
    let good = encode_orders(&sample_orders());
    let with = |i: usize, b: u8| {
        let mut v = good.clone();
        v[i] = b;
        decode_orders(&v).unwrap_err()
    };
    assert_eq!(with(0, b'X'), BadMagic);
    assert_eq!(with(3, 2), UnsupportedVersion(2));
    assert_eq!(with(4, 2), UnexpectedMessage(2));
    assert_eq!(with(7, 1), ReservedNotZero);
    assert_eq!(with(12, 9), UnknownCommand(9));
    assert_eq!(with(8, 4), TrailingBytes);
    assert_eq!(with(9, 255), Truncated, "宣稱有六萬多筆命令");
    for n in 0..good.len() {
        assert_eq!(decode_orders(&good[..n]), Err(Truncated), "{n}");
    }
    assert_eq!(
        decode_force(b"CWL\x01\x02\0\0\0\x01\0\x05\0\0"),
        Err(UnknownKind(5))
    );
}

/// 亂改或亂編的位元組只能得到錯誤或合法結構，不能 panic。
#[test]
fn random_bytes_never_panic() {
    let mut state = 1u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let good = encode_orders(&sample_orders());
    for _ in 0..200_000 {
        let mut v = good.clone();
        for _ in 0..next() % 4 {
            let i = next() as usize % v.len();
            v[i] = next() as u8;
        }
        v.truncate(next() as usize % (v.len() + 1));
        if let Ok(orders) = decode_orders(&v) {
            assert_eq!(decode_orders(&encode_orders(&orders)).unwrap(), orders);
        }
        let _ = decode_force(&v);
        let _ = Init::decode(&v);
        let _ = Turn::decode(&v, Side::Red);
    }
}

/// 編碼端遇到地圖外的座標時，解碼後仍然是地圖外，不會變成合法格子。
#[test]
fn off_map_cells_stay_off_map() {
    let map = Map::parse("R . B").unwrap();
    for (q, r) in [
        (-1, 0),
        (0, -1),
        (i16::MAX, 0),
        (i16::MIN, i16::MIN),
        (0, i16::MAX),
    ] {
        let o = Order {
            unit: 0,
            command: Command::Attack(Hex { q, r }),
        };
        let back = decode_orders(&encode_orders(&[o])).unwrap();
        let Command::Attack(h) = back[0].command else {
            panic!()
        };
        assert_eq!(map.terrain(h), None, "{q},{r}");
    }
}

/// 玩家照文件寫程式，所以代碼表必須和實際的編碼一致。
#[test]
fn documented_codes_match_the_encoding() {
    let doc = include_str!("../../../docs/ABI.md");
    let kinds = [
        (Kind::Infantry, "步兵"),
        (Kind::Armor, "裝甲"),
        (Kind::Artillery, "砲兵"),
        (Kind::Recon, "偵察"),
        (Kind::Engineer, "工兵"),
    ];
    let terrains = [
        (Terrain::Plain, "平原"),
        (Terrain::Forest, "森林"),
        (Terrain::Mountain, "山地"),
        (Terrain::River, "河流"),
        (Terrain::Road, "道路"),
        (Terrain::City, "城市"),
    ];
    let row = |code: u8| {
        let start = format!("| {code} | ");
        let table = &doc[doc.find("| 代碼 | 兵種 | 地形 |").unwrap()..];
        let line = table.lines().find(|l| l.starts_with(&start)).unwrap();
        let mut cells = line.split('|').skip(2).map(|c| c.trim().to_string());
        (cells.next().unwrap(), cells.next().unwrap())
    };
    for (kind, name) in kinds {
        let pos = at(0, 0);
        let code = encode_force(&[Placement { kind, pos }])[10];
        assert_eq!(row(code).0, name);
    }
    for (terrain, name) in terrains {
        assert!(row(terrain as u8).1.starts_with(name), "{name}");
    }
}
