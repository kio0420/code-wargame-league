use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use bot_abi::MAX_OUTPUT;
use wasmtime::{
    Config, Engine, ExternType, FuncType, Memory, Module, OperatorCost, ResourceLimiter, Store,
    Trap, TypedFunc, ValType, WasmFeatures,
};

pub const MAX_WASM_BYTES: usize = 1024 * 1024;
pub const MAX_MEMORY: usize = 32 * 1024 * 1024;
/// 啟動函式、`alloc` 與 `init` 合計。
pub const INIT_FUEL: u64 = 100_000_000;
/// 每回合的 `alloc` 與 `turn` 合計。沒用完的不會留到下回合。
pub const TURN_FUEL: u64 = 20_000_000;
pub const MAX_TABLES: u32 = 16;
/// 所有表格合計。
pub const MAX_TABLE_ELEMENTS: usize = 100_000;

const MAX_STACK: usize = 512 * 1024;
/// 單次呼叫的實際時間上限。正常的呼叫遠低於這個值，只作為緊急保護。
const WALL_LIMIT: Duration = Duration::from_secs(20);
const TIMED_OUT: &str = "超過實際時間上限";
const TICK: Duration = Duration::from_millis(20);

/// 指揮官自己造成的失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    FileTooLarge(usize),
    InvalidModule(String),
    ImportsNotAllowed(String),
    MissingExport(&'static str),
    WrongExportType(&'static str),
    TooMuchMemory,
    TooManyTables,
    OutOfFuel,
    StackOverflow,
    /// 程式自行中止，例如除以零、存取越界、執行到 `unreachable`。
    Crashed(String),
    /// `alloc` 給的區域放不下輸入。
    BadAllocation,
    OutputTooLarge(u32),
    OutputOutOfBounds,
    BadOutput(bot_abi::DecodeError),
    BadDeployment(game_core::SetupError),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::FileTooLarge(n) => write!(f, "檔案 {n} 位元組，上限 {MAX_WASM_BYTES}"),
            Failure::InvalidModule(why) => write!(f, "不是可接受的 WASM：{why}"),
            Failure::ImportsNotAllowed(name) => write!(f, "不可匯入任何函式，卻匯入了 {name}"),
            Failure::MissingExport(name) => write!(f, "缺少匯出 {name}"),
            Failure::WrongExportType(name) => write!(f, "匯出 {name} 的型別不對"),
            Failure::TooMuchMemory => write!(f, "一開始就要求超過 32 MB 記憶體"),
            Failure::TooManyTables => write!(f, "表格超過上限"),
            Failure::OutOfFuel => write!(f, "運算量用完"),
            Failure::StackOverflow => write!(f, "堆疊溢位"),
            Failure::Crashed(why) => write!(f, "程式中止：{why}"),
            Failure::BadAllocation => write!(f, "alloc 給的位址放不下輸入"),
            Failure::OutputTooLarge(n) => write!(f, "輸出 {n} 位元組，上限 {MAX_OUTPUT}"),
            Failure::OutputOutOfBounds => write!(f, "輸出的位址超出記憶體"),
            Failure::BadOutput(why) => write!(f, "輸出格式錯誤：{why:?}"),
            Failure::BadDeployment(why) => write!(f, "部署不合法：{why:?}"),
        }
    }
}

/// 機器或平台造成的問題。該場要重跑，不能判負。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Infra(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    Failure(Failure),
    Infra(Infra),
}

impl From<Failure> for CallError {
    fn from(f: Failure) -> Self {
        CallError::Failure(f)
    }
}

fn infra(why: impl fmt::Display) -> CallError {
    CallError::Infra(Infra(why.to_string()))
}

/// 大多數指令收 1 fuel。下列指令要呼叫 Wasmtime 內部的函式，慢上數十倍，
/// 只收 1 的話，指揮官不必超過 fuel 就能讓一場對戰拖上好幾分鐘。
fn costs() -> OperatorCost {
    let mut cost = OperatorCost::new();
    cost.RefFunc = 50;
    cost.MemoryGrow = 100;
    cost.TableGrow = 100;
    cost.ElemDrop = 50;
    cost.TableInit = 20;
    cost.TableFill = 20;
    cost.TableCopy = 20;
    cost.MemoryFill = 10;
    cost.MemoryCopy = 10;
    cost.MemoryInit = 10;
    cost.CallIndirect = 10;
    // 讀取沒有快取的位置要等主記憶體，比一般指令慢上百倍。但絕大多數讀取都有快取，收太高會
    // 害正當的指揮官用完運算量，所以只收 3，剩下的由每日比賽的時間額度防範。
    macro_rules! waits_for_memory {
        ($($op:ident)*) => { $(cost.$op = 3;)* };
    }
    waits_for_memory!(
        TableGet
        I32Load I64Load F32Load F64Load I32Load8S I32Load8U I32Load16S I32Load16U I64Load8S I64Load8U I64Load16S I64Load16U I64Load32S I64Load32U V128Load V128Load8x8S V128Load8x8U V128Load16x4S V128Load16x4U V128Load32x2S V128Load32x2U V128Load8Splat V128Load16Splat V128Load32Splat V128Load64Splat V128Load32Zero V128Load64Zero V128Load8Lane V128Load16Lane V128Load32Lane V128Load64Lane
    );
    cost
}

/// 看不見或會改變文字方向的字元，可以用來偽裝訊息與名稱。
pub fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}'
        | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

/// 錯誤訊息可能引用不可信的檔案內容。去掉能操控終端機的字元，並限制長度。
pub fn clean(text: &str) -> String {
    let safe = |c: char| {
        if c.is_control() || is_hidden(c) {
            '\u{fffd}'
        } else {
            c
        }
    };
    text.chars().take(300).map(safe).collect()
}

/// 編譯與執行指揮官的環境。整個程式共用一個即可。
pub struct Sandbox {
    engine: Engine,
    wall_ticks: u64,
    stop: Arc<AtomicBool>,
}

impl Sandbox {
    pub fn new() -> Result<Self, Infra> {
        Self::with_wall_limit(WALL_LIMIT)
    }

    /// 自訂實際時間上限，供測試使用。
    pub fn with_wall_limit(limit: Duration) -> Result<Self, Infra> {
        let mut config = Config::new();
        // 先全部關閉，再逐項開啟，升級 Wasmtime 時才不會悄悄多出功能。
        config.wasm_features(WasmFeatures::all(), false);
        config.wasm_features(
            WasmFeatures::MUTABLE_GLOBAL
                | WasmFeatures::SATURATING_FLOAT_TO_INT
                | WasmFeatures::SIGN_EXTENSION
                | WasmFeatures::MULTI_VALUE
                | WasmFeatures::BULK_MEMORY
                | WasmFeatures::REFERENCE_TYPES
                | WasmFeatures::EXTENDED_CONST
                | WasmFeatures::FLOATS
                | WasmFeatures::SIMD,
            true,
        );
        config
            .concurrency_support(false)
            .consume_fuel(true)
            .operator_cost(costs())
            .epoch_interruption(true)
            .cranelift_nan_canonicalization(true)
            .max_wasm_stack(MAX_STACK)
            .wasm_backtrace_max_frames(None);
        let engine = Engine::new(&config).map_err(|e| Infra(format!("{e:#}")))?;

        let stop = Arc::new(AtomicBool::new(false));
        let (ticker, stopped) = (engine.weak(), stop.clone());
        std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                std::thread::sleep(TICK);
                match ticker.upgrade() {
                    Some(engine) => engine.increment_epoch(),
                    None => break,
                }
            }
        });
        // 多一格，確保至少給足指定的時間。
        let wall_ticks = limit.as_millis().div_ceil(TICK.as_millis()) as u64 + 1;
        Ok(Sandbox {
            engine,
            wall_ticks,
            stop,
        })
    }

    /// 檢查並編譯指揮官，不會執行它的任何程式碼。
    ///
    /// 編譯不計 fuel，也無法中斷，惡意檔案可以讓它跑好幾分鐘。沒檢查過的檔案必須先在
    /// 可以強制結束的獨立程序裡試編譯，見 `league-cli` 的 `precheck`。
    pub fn load(&self, wasm: &[u8]) -> Result<Commander, Failure> {
        if wasm.len() > MAX_WASM_BYTES {
            return Err(Failure::FileTooLarge(wasm.len()));
        }
        let module = Module::from_binary(&self.engine, wasm)
            .map_err(|e| Failure::InvalidModule(clean(&format!("{e:#}"))))?;
        if let Some(i) = module.imports().next() {
            let name = format!("{}.{}", i.module(), i.name());
            return Err(Failure::ImportsNotAllowed(clean(&name)));
        }
        match module.get_export("memory") {
            Some(ExternType::Memory(m)) => {
                if m.minimum() * m.page_size() > MAX_MEMORY as u64 {
                    return Err(Failure::TooMuchMemory);
                }
            }
            Some(_) => return Err(Failure::WrongExportType("memory")),
            None => return Err(Failure::MissingExport("memory")),
        }
        for (name, params, result) in [
            ("alloc", 1, ValType::I32),
            ("init", 2, ValType::I64),
            ("turn", 2, ValType::I64),
        ] {
            let expected = FuncType::new(&self.engine, vec![ValType::I32; params], [result]);
            match module.get_export(name) {
                Some(ExternType::Func(f)) if FuncType::eq(&f, &expected) => {}
                Some(_) => return Err(Failure::WrongExportType(name)),
                None => return Err(Failure::MissingExport(name)),
            }
        }
        if module.resources_required().num_tables > MAX_TABLES {
            return Err(Failure::TooManyTables);
        }
        Ok(Commander {
            module,
            usage: Arc::default(),
        })
    }

    /// 為一場對戰建立全新的執行個體，並執行它的啟動函式。
    pub fn start(&self, commander: &Commander) -> Result<Instance, CallError> {
        commander.usage.measure(|| self.instantiate(commander))
    }

    fn instantiate(&self, commander: &Commander) -> Result<Instance, CallError> {
        let mut store = Store::new(&self.engine, Limits::default());
        store.limiter(|limits| limits);
        store.set_fuel(INIT_FUEL).map_err(infra)?;
        store.set_epoch_deadline(self.wall_ticks);
        let instance = match wasmtime::Instance::new(&mut store, &commander.module, &[]) {
            Ok(instance) => instance,
            // 建立時表格超過上限，錯誤不是 Trap，要從限制器得知。
            Err(_) if store.data().table_denied => return Err(Failure::TooManyTables.into()),
            Err(e) => return Err(classify(&e)),
        };
        // 匯出與型別已在 `load` 檢查過。
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| infra("找不到 memory"))?;
        Ok(Instance {
            alloc: instance
                .get_typed_func(&mut store, "alloc")
                .map_err(infra)?,
            init: instance.get_typed_func(&mut store, "init").map_err(infra)?,
            turn: instance.get_typed_func(&mut store, "turn").map_err(infra)?,
            memory,
            store,
            wall_ticks: self.wall_ticks,
            usage: commander.usage.clone(),
        })
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// 編譯好的指揮官。可重複使用，本身不含任何執行狀態。
pub struct Commander {
    module: Module,
    usage: Arc<Usage>,
}

impl Commander {
    /// 到目前為止所有對戰實際花掉的執行時間。每次執行都不同，不可以影響勝負。
    pub fn time_spent(&self) -> Duration {
        Duration::from_nanos(self.usage.nanos.load(Ordering::Relaxed))
    }

    /// 超過實際時間上限而讓對戰作廢的次數。
    pub fn timeouts(&self) -> u32 {
        self.usage.timeouts.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
struct Usage {
    nanos: AtomicU64,
    timeouts: AtomicU32,
}

impl Usage {
    fn measure<T>(&self, f: impl FnOnce() -> Result<T, CallError>) -> Result<T, CallError> {
        let begun = Instant::now();
        let result = f();
        let nanos = begun.elapsed().as_nanos() as u64;
        self.nanos.fetch_add(nanos, Ordering::Relaxed);
        if matches!(&result, Err(CallError::Infra(why)) if why.0 == TIMED_OUT) {
            self.timeouts.fetch_add(1, Ordering::Relaxed);
        }
        result
    }
}

/// 一場對戰中的指揮官。每場都是新的，所以記憶體不會帶到下一場。
pub struct Instance {
    store: Store<Limits>,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    init: TypedFunc<(u32, u32), u64>,
    turn: TypedFunc<(u32, u32), u64>,
    wall_ticks: u64,
    usage: Arc<Usage>,
}

impl Instance {
    /// 使用啟動函式剩下的 fuel。
    pub fn init(&mut self, input: &[u8]) -> Result<Vec<u8>, CallError> {
        self.call(self.init.clone(), input)
    }

    pub fn turn(&mut self, input: &[u8]) -> Result<Vec<u8>, CallError> {
        self.store.set_fuel(TURN_FUEL).map_err(infra)?;
        self.call(self.turn.clone(), input)
    }

    /// 目前這一輪剩下的 fuel。
    pub fn fuel_left(&self) -> u64 {
        self.store.get_fuel().unwrap_or(0)
    }

    /// 讀取指揮官的記憶體，供測試與除錯使用。超出範圍時回傳空的內容。
    pub fn peek(&self, range: std::ops::Range<usize>) -> Vec<u8> {
        let memory = self.memory.data(&self.store);
        memory.get(range).unwrap_or_default().to_vec()
    }

    fn call(&mut self, f: TypedFunc<(u32, u32), u64>, input: &[u8]) -> Result<Vec<u8>, CallError> {
        let usage = self.usage.clone();
        usage.measure(|| self.run(f, input))
    }

    fn run(&mut self, f: TypedFunc<(u32, u32), u64>, input: &[u8]) -> Result<Vec<u8>, CallError> {
        let length = u32::try_from(input.len()).map_err(infra)?;
        self.store.set_epoch_deadline(self.wall_ticks);
        let at = self
            .alloc
            .call(&mut self.store, length)
            .map_err(|e| classify(&e))?;
        range(at, length)
            .and_then(|r| self.memory.data_mut(&mut self.store).get_mut(r))
            .ok_or(Failure::BadAllocation)?
            .copy_from_slice(input);
        let packed = f
            .call(&mut self.store, (at, length))
            .map_err(|e| classify(&e))?;
        let (at, length) = ((packed >> 32) as u32, packed as u32);
        if length as usize > MAX_OUTPUT {
            return Err(Failure::OutputTooLarge(length).into());
        }
        let output = range(at, length)
            .and_then(|r| self.memory.data(&self.store).get(r))
            .ok_or(Failure::OutputOutOfBounds)?;
        Ok(output.to_vec())
    }
}

fn range(at: u32, length: u32) -> Option<std::ops::Range<usize>> {
    let end = at.checked_add(length)?;
    Some(at as usize..end as usize)
}

/// 只有確定是指揮官造成的才算它的失敗，其餘一律視為平台問題。
fn classify(e: &wasmtime::Error) -> CallError {
    match e.downcast_ref::<Trap>() {
        Some(Trap::OutOfFuel) => Failure::OutOfFuel.into(),
        Some(Trap::StackOverflow) => Failure::StackOverflow.into(),
        Some(Trap::Interrupt) => infra(TIMED_OUT),
        Some(
            trap @ (Trap::MemoryOutOfBounds
            | Trap::TableOutOfBounds
            | Trap::IndirectCallToNull
            | Trap::BadSignature
            | Trap::IntegerOverflow
            | Trap::IntegerDivisionByZero
            | Trap::BadConversionToInteger
            | Trap::UnreachableCodeReached
            | Trap::NullReference),
        ) => Failure::Crashed(trap.to_string()).into(),
        _ => infra(format!("{e:#}")),
    }
}

/// 超過上限時，`memory.grow` 與 `table.grow` 照 WASM 規格回傳 -1，由指揮官自己處理。
/// 在上限內卻失敗，代表機器記憶體不足，必須中止並重跑，否則結果會因機器而異。
#[derive(Default)]
struct Limits {
    table_elements: usize,
    table_denied: bool,
}

impl ResourceLimiter for Limits {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(desired <= MAX_MEMORY.min(maximum.unwrap_or(usize::MAX)))
    }

    fn memory_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        Err(error.context("系統無法提供上限內的記憶體"))
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let total = self.table_elements + (desired - current);
        let allowed = total <= MAX_TABLE_ELEMENTS && maximum.is_none_or(|m| desired <= m);
        if allowed {
            self.table_elements = total;
        } else {
            self.table_denied = true;
        }
        Ok(allowed)
    }

    fn table_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        Err(error.context("系統無法提供上限內的表格"))
    }
}
