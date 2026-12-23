//! 在獨立程序裡試編譯指揮官。
//!
//! 編譯 WASM 不計 fuel 也無法中斷，刻意設計的 1 MB 檔案可以讓它跑好幾分鐘。
//! 一般指揮官不到 1 秒，因此超過上限就強制結束並拒絕。
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use bot_host::Sandbox;

pub const WORKER: &str = "__precheck";
const LIMIT: Duration = Duration::from_secs(10);

pub fn check(path: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("找不到自己的執行檔：{e}"))?;
    let mut child = Command::new(exe)
        .args([WORKER, path])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("無法啟動檢查程序：{e}"))?;
    let begun = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if begun.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{path}：編譯超過 {} 秒，拒絕", LIMIT.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    if status.success() {
        return Ok(());
    }
    let mut why = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut why);
    }
    let why = why.trim().trim_start_matches("錯誤：");
    let why = if why.is_empty() {
        "編譯程序異常結束"
    } else {
        why
    };
    Err(format!("{path}：{why}"))
}

pub fn worker(wasm: &[u8]) -> Result<(), String> {
    let sandbox = Sandbox::new().map_err(|e| e.0)?;
    sandbox.load(wasm).map(|_| ()).map_err(|e| {
        // 訊息可能含有檔案裡的文字；限制長度，避免塞滿管線。
        e.to_string().chars().take(500).collect()
    })
}
