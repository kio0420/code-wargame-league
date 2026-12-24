//! 用所有處理器核心平行處理，結果依原本的順序排列。
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

pub fn map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Result<Vec<R>, String> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![]);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let worker = || {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(n) else { break };
                    let result = f(item);
                    if let Ok(mut results) = results.lock() {
                        results.push((n, result));
                    }
                }
            };
            // 指揮官與主程式共用堆疊，所以需要大一點。
            let worker = std::thread::Builder::new()
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, worker);
            // 開不了更多執行緒時，其他執行緒會做完；一個都沒有則由下面檢查。
            if worker.is_err() {
                break;
            }
        }
    });
    let mut results = results.into_inner().map_err(|_| "對戰執行緒當掉")?;
    if results.len() != items.len() {
        return Err("有場次沒有完成，請重跑".into());
    }
    results.sort_by_key(|r| r.0);
    Ok(results.into_iter().map(|r| r.1).collect())
}
