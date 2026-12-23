use bot_abi::{Init, Turn, encode_force, encode_orders};
use game_core::{Command, Hex, Map, Order, Placement, Side, Terrain};

/// 開局後不變的資訊。
pub struct Info {
    pub map: Map,
    /// 對稱地圖上一律是紅方，見 [`Commander`]。
    pub me: Side,
    pub home: Hex,
    pub enemy_home: Hex,
    pub budget: u32,
    pub deploy_radius: u32,
    /// 這場專用的隨機種子；每回合另有 `Turn::seed`。
    pub seed: u64,
}

/// 你的指揮官。同一場從頭到尾是同一個值，可以用欄位記住歷史。
pub trait Strategy {
    /// 建立策略並決定部署。
    fn deploy(info: &Info) -> (Self, Vec<Placement>)
    where
        Self: Sized;
    /// 每回合呼叫一次。沒有命令的單位會待命。
    fn turn(&mut self, info: &Info, turn: &Turn) -> Vec<Order>;
}

/// 把二進位訊息轉給策略。
///
/// 同分時的選擇難免偏向某個方向。在對稱地圖上，藍方先轉成紅方的視角再思考，
/// 雙方才會做出完全對應的決定，不會有先後手偏差。
pub struct Commander<S> {
    info: Info,
    side: Side,
    rotated: bool,
    strategy: S,
}

impl<S: Strategy> Commander<S> {
    /// 輸入來自平台，格式不符代表版本不合，直接中止。
    pub fn init(input: &[u8]) -> (Self, Vec<u8>) {
        let init = Init::decode(input).expect("開局資訊");
        let map = map_of(&init);
        let rotated = init.side == Side::Blue && map.is_symmetric();
        let me = if rotated { Side::Red } else { init.side };
        let info = Info {
            home: map.hq(me),
            enemy_home: map.hq(me.enemy()),
            me,
            map,
            budget: init.budget,
            deploy_radius: init.deploy_radius.into(),
            seed: init.seed,
        };
        let (strategy, mut force) = S::deploy(&info);
        let commander = Commander {
            info,
            side: init.side,
            rotated,
            strategy,
        };
        for p in &mut force {
            commander.turn_around(&mut p.pos);
        }
        (commander, encode_force(&force))
    }

    pub fn turn(&mut self, input: &[u8]) -> Vec<u8> {
        let mut turn = Turn::decode(input, self.side).expect("回合資訊");
        if self.rotated {
            turn.units
                .iter_mut()
                .for_each(|u| self.turn_around(&mut u.pos));
            turn.enemies
                .iter_mut()
                .for_each(|e| self.turn_around(&mut e.pos));
            turn.works
                .iter_mut()
                .for_each(|w| self.turn_around(&mut w.pos));
            for c in &mut turn.cities {
                self.turn_around(&mut c.pos);
                c.owner = c.owner.map(Side::enemy);
            }
            // 平台依位置排序，旋轉後剛好相反；還原成紅方會看到的順序。
            turn.works.reverse();
            turn.cities.reverse();
        }
        let mut orders = self.strategy.turn(&self.info, &turn);
        for o in &mut orders {
            match &mut o.command {
                Command::Move(path) => path.iter_mut().for_each(|h| self.turn_around(h)),
                Command::Attack(at) | Command::BuildBridge(at) => self.turn_around(at),
                Command::Hold | Command::Fortify => {}
            }
        }
        encode_orders(&orders)
    }

    fn turn_around(&self, h: &mut Hex) {
        if self.rotated {
            let (a, b) = (self.info.home, self.info.enemy_home);
            *h = Hex {
                q: a.q + b.q - h.q,
                r: a.r + b.r - h.r,
            };
        }
    }
}

fn map_of(init: &Init) -> Map {
    let (red, blue) = match init.side {
        Side::Red => (init.own_hq, init.enemy_hq),
        Side::Blue => (init.enemy_hq, init.own_hq),
    };
    let mut text = String::new();
    let mut terrain = init.terrain.iter();
    for row in 0..init.height {
        for col in 0..init.width {
            let here = Hex::from_offset(col, row);
            text.push(match terrain.next().expect("地形數量") {
                _ if here == red => 'R',
                _ if here == blue => 'B',
                Terrain::Plain => '.',
                Terrain::Forest => 'f',
                Terrain::Mountain => '^',
                Terrain::River => '~',
                Terrain::Road => '=',
                Terrain::City => 'C',
            });
        }
        text.push('\n');
    }
    Map::parse(&text).expect("平台給的地圖")
}

/// 直接接收位元組的指揮官。WASM 與原生測試使用同一段程式。
pub trait Bytes {
    fn init(&mut self, input: &[u8]) -> Vec<u8>;
    fn turn(&mut self, input: &[u8]) -> Vec<u8>;
}

impl<S: Strategy> Bytes for Option<Commander<S>> {
    fn init(&mut self, input: &[u8]) -> Vec<u8> {
        let (commander, output) = Commander::init(input);
        *self = Some(commander);
        output
    }

    fn turn(&mut self, input: &[u8]) -> Vec<u8> {
        self.as_mut().expect("先呼叫 init").turn(input)
    }
}

/// 匯出 `docs/ABI.md` 規定的函式。
#[macro_export]
macro_rules! commander {
    ($strategy:ty) => {
        use std::sync::Mutex;

        static INPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        static OUTPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        static STATE: Mutex<Option<$crate::Commander<$strategy>>> = Mutex::new(None);

        fn reply(bytes: Vec<u8>) -> u64 {
            let mut output = OUTPUT.lock().unwrap();
            *output = bytes;
            ((output.as_ptr() as usize as u64) << 32) | output.len() as u64
        }

        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        extern "C" fn alloc(length: u32) -> u32 {
            let mut input = INPUT.lock().unwrap();
            input.clear();
            input.resize(length as usize, 0);
            input.as_ptr() as usize as u32
        }

        // 平台一定把輸入寫在剛才 `alloc` 給的位置，所以直接讀那塊緩衝區。
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        extern "C" fn init(_pointer: u32, _length: u32) -> u64 {
            let mut state = STATE.lock().unwrap();
            reply($crate::Bytes::init(&mut *state, &INPUT.lock().unwrap()))
        }

        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        extern "C" fn turn(_pointer: u32, _length: u32) -> u64 {
            let mut state = STATE.lock().unwrap();
            reply($crate::Bytes::turn(&mut *state, &INPUT.lock().unwrap()))
        }
    };
}
