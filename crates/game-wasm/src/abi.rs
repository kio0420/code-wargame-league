//! JavaScript 與 WASM 之間傳遞 JSON 的最小介面。
//!
//! 呼叫端先用 `alloc` 取得空間並寫入請求，再呼叫 `call`；`call` 會接手並釋放請求。
//! 回傳值高 32 位元是位址、低 32 位元是長度，讀完後以 `dealloc` 釋放。
#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::Session;

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr` 與 `len` 必須來自 `alloc` 或 `call`，而且只能釋放一次。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// # Safety
/// `ptr` 與 `len` 必須來自 `alloc`，呼叫後不得再使用。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call(ptr: *mut u8, len: usize) -> u64 {
    let request = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    let reply = SESSION.with_borrow_mut(|s| s.call(&request));
    let reply = reply.into_bytes().into_boxed_slice();
    let len = reply.len() as u64;
    let ptr = Box::into_raw(reply).cast::<u8>() as u64;
    ptr << 32 | len
}
