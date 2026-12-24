//! 在獨立程序裡試編譯指揮官。
//!
//! 編譯 WASM 不計 fuel 也無法中斷，刻意設計的 1 MB 檔案可以讓它跑好幾分鐘。
//! 一般指揮官不到 1 秒，因此超過上限就強制結束並拒絕。
use std::{
    io::Read,
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

use bot_host::Sandbox;

pub const WORKER: &str = "__precheck";
const LIMIT: Duration = Duration::from_secs(10);
/// 一般指揮官不到 30 MB。
const MAX_MEMORY_MB: u64 = 1024;

pub fn check(path: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("找不到自己的執行檔：{e}"))?;
    let mut child = Command::new(exe)
        .args([WORKER, path])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("無法啟動檢查程序：{e}"))?;
    let status = supervise(&mut child, LIMIT, MAX_MEMORY_MB).map_err(|e| format!("{path}：{e}"))?;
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

/// 等程序結束；超過任何一項上限就強制結束它。
fn supervise(child: &mut Child, limit: Duration, max_mb: u64) -> Result<ExitStatus, String> {
    let begun = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(status);
        }
        let why = if begun.elapsed() > limit {
            format!("編譯超過 {} 秒，拒絕", limit.as_secs())
        } else if memory_mb(child.id()) > max_mb {
            format!("編譯使用超過 {max_mb} MB 記憶體，拒絕")
        } else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let _ = child.kill();
        let _ = child.wait();
        return Err(why);
    }
}

/// 程序目前使用的記憶體。只支援 Linux，也就是正式賽的環境；其他系統只有時間上限。
fn memory_mb(process: u32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{process}/status")).unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"));
    let kb = line.and_then(|l| l.trim().trim_end_matches(" kB").parse::<u64>().ok());
    kb.unwrap_or(0) / 1024
}

pub fn worker(wasm: &[u8]) -> Result<(), String> {
    let sandbox = Sandbox::new().map_err(|e| e.0)?;
    sandbox.load(wasm).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn processes_over_a_limit_are_killed() {
        let run = |limit, max_mb| {
            let mut child = Command::new("sleep").arg("30").spawn().unwrap();
            let why = supervise(&mut child, limit, max_mb).unwrap_err();
            assert!(child.try_wait().unwrap().is_some(), "程序應該已經結束");
            why
        };
        let long = Duration::from_secs(20);
        assert!(run(long, 0).contains("記憶體"));
        assert!(run(Duration::ZERO, 1000).contains("秒"));
        let mut child = Command::new("true").spawn().unwrap();
        assert!(supervise(&mut child, long, 1000).unwrap().success());
    }
}
