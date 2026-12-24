//! Calling-convention shim for `unrar_sys` on 32-bit Windows (`i686-pc-windows-msvc`).
//!
//! Upstream `unrar_sys 0.5.8` declares UnRAR's DLL API as `extern "C"`, while on x86 MSVC
//! `dll.hpp` exports `__stdcall` (`PASCAL` / `CALLBACK`) symbols (`_RAR*@N`). This module
//! exports the 6 `cdecl` symbols expected by `unrar_sys` and forwards them to the real
//! `__stdcall` symbols in `libunrar.a`, bridging the callback calling convention safely.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::sync::{Mutex, OnceLock};

type CdeclCallback = extern "C" fn(c_uint, isize, isize, isize) -> c_int;
type StdcallCallback = extern "system" fn(c_uint, isize, isize, isize) -> c_int;

unsafe extern "system" {
    #[link_name = "RAROpenArchiveEx"]
    fn sys_open_archive_ex(data: *const c_void) -> *const c_void;
    #[link_name = "RARCloseArchive"]
    fn sys_close_archive(handle: *const c_void) -> c_int;
    #[link_name = "RARReadHeaderEx"]
    fn sys_read_header_ex(handle: *const c_void, header_data: *const c_void) -> c_int;
    #[link_name = "RARProcessFileW"]
    fn sys_process_file_w(
        handle: *const c_void,
        operation: c_int,
        dest_path: *const u16,
        dest_name: *const u16,
    ) -> c_int;
    #[link_name = "RARSetCallback"]
    fn sys_set_callback(handle: *const c_void, cb: Option<StdcallCallback>, user_data: isize);
    #[link_name = "RARSetPassword"]
    fn sys_set_password(handle: *const c_void, password: *const c_char);
}

fn callbacks() -> &'static Mutex<HashMap<usize, CdeclCallback>> {
    static MAP: OnceLock<Mutex<HashMap<usize, CdeclCallback>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe extern "system" fn stdcall_trampoline(
    msg: c_uint,
    user_data: isize,
    p1: isize,
    p2: isize,
) -> c_int {
    let key = user_data as usize;
    let cb = callbacks().lock().ok().and_then(|m| m.get(&key).copied());
    if let Some(f) = cb {
        f(msg, user_data, p1, p2)
    } else {
        0
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn RAROpenArchiveEx(data: *const c_void) -> *const c_void {
    unsafe { sys_open_archive_ex(data) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn RARCloseArchive(handle: *const c_void) -> c_int {
    unsafe { sys_close_archive(handle) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn RARReadHeaderEx(
    handle: *const c_void,
    header_data: *const c_void,
) -> c_int {
    unsafe { sys_read_header_ex(handle, header_data) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn RARProcessFileW(
    handle: *const c_void,
    operation: c_int,
    dest_path: *const u16,
    dest_name: *const u16,
) -> c_int {
    unsafe { sys_process_file_w(handle, operation, dest_path, dest_name) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn RARSetCallback(
    handle: *const c_void,
    callback: Option<CdeclCallback>,
    user_data: isize,
) {
    let key = user_data as usize;
    match callback {
        Some(cb) => {
            if let Ok(mut map) = callbacks().lock() {
                map.insert(key, cb);
            }
            unsafe { sys_set_callback(handle, Some(stdcall_trampoline), user_data) };
        }
        None => {
            if let Ok(mut map) = callbacks().lock() {
                map.remove(&key);
            }
            unsafe { sys_set_callback(handle, None, user_data) };
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn RARSetPassword(handle: *const c_void, password: *const c_char) {
    unsafe { sys_set_password(handle, password) }
}
