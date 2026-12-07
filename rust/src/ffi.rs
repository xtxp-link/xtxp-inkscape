//! The C interface Inkscape calls (`src/xtxp/xtxp-core.h`). Strings are
//! UTF-8; every returned string is freed with `xtxp_string_free`. A
//! failing call returns NULL or -1 and, where it takes `err`, sets it to a
//! message the caller frees.

use crate::{Bridge, LocalOp};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

pub struct XtxpBridge(Bridge);

fn out(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).unwrap().into_raw()
}

unsafe fn text<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        None
    } else {
        CStr::from_ptr(p).to_str().ok()
    }
}

unsafe fn set_err(err: *mut *mut c_char, msg: impl ToString) {
    if !err.is_null() {
        *err = out(msg.to_string());
    }
}

/// Runs `f`, turning an error or a panic into `fail` and `*err`.
unsafe fn guard<T>(err: *mut *mut c_char, fail: T, f: impl FnOnce() -> Result<T, String>) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            set_err(err, e);
            fail
        }
        Err(_) => {
            set_err(err, "internal error (panic)");
            fail
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_open(
    dir: *const c_char,
    address: *const c_char,
    err: *mut *mut c_char,
) -> *mut XtxpBridge {
    guard(err, std::ptr::null_mut(), || {
        let dir = text(dir).ok_or("dir is not UTF-8")?;
        let address = text(address).ok_or("address is not UTF-8")?;
        let b = Bridge::open(Path::new(dir), address).map_err(|e| e.to_string())?;
        Ok(Box::into_raw(Box::new(XtxpBridge(b))))
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_close(b: *mut XtxpBridge) {
    if !b.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(Box::from_raw(b))));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_is_empty(b: *mut XtxpBridge) -> c_int {
    guard(std::ptr::null_mut(), -1, || Ok((*b).0.is_empty() as c_int))
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_snapshot(b: *mut XtxpBridge) -> *mut c_char {
    guard(std::ptr::null_mut(), std::ptr::null_mut(), || Ok(out((*b).0.snapshot())))
}

/// `ops_json` is a JSON array of local ops; returns a JSON array of the
/// keys of inserted elements, in document order.
#[no_mangle]
pub unsafe extern "C" fn xtxp_apply_local(
    b: *mut XtxpBridge,
    ops_json: *const c_char,
    summary: *const c_char,
    live: c_int,
    err: *mut *mut c_char,
) -> *mut c_char {
    guard(err, std::ptr::null_mut(), || {
        let ops: Vec<LocalOp> =
            serde_json::from_str(text(ops_json).ok_or("ops not UTF-8")?).map_err(|e| e.to_string())?;
        let keys = (*b)
            .0
            .apply_local(&ops, text(summary).unwrap_or("Edit"), live != 0)
            .map_err(|e| e.to_string())?;
        Ok(out(serde_json::to_string(&keys).unwrap()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_take_patches(b: *mut XtxpBridge) -> *mut c_char {
    guard(std::ptr::null_mut(), std::ptr::null_mut(), || {
        Ok(out(serde_json::to_string(&(*b).0.take_patches()).unwrap()))
    })
}

struct Callback {
    f: extern "C" fn(*mut c_void),
    user: *mut c_void,
}
// The caller promises `user` may be used from the follow thread.
unsafe impl Send for Callback {}
unsafe impl Sync for Callback {}

impl Callback {
    fn call(&self) {
        (self.f)(self.user)
    }
}

/// Starts following; `on_change(user)` is called from the follow thread.
#[no_mangle]
pub unsafe extern "C" fn xtxp_start_follow(
    b: *mut XtxpBridge,
    on_change: extern "C" fn(*mut c_void),
    user: *mut c_void,
) -> c_int {
    guard(std::ptr::null_mut(), -1, || {
        let cb = Callback { f: on_change, user };
        (*b).0.start_follow(Box::new(move || cb.call()));
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_stop_follow(b: *mut XtxpBridge) {
    guard(std::ptr::null_mut(), (), || {
        (*b).0.stop_follow();
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_status(b: *mut XtxpBridge) -> *mut c_char {
    guard(std::ptr::null_mut(), std::ptr::null_mut(), || {
        Ok(out(serde_json::to_string(&(*b).0.status()).unwrap()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_set_paused(b: *mut XtxpBridge, paused: c_int) -> c_int {
    guard(std::ptr::null_mut(), -1, || {
        (*b).0.set_paused(paused != 0).map_err(|e| e.to_string())?;
        Ok(0)
    })
}

/// Blocks while it talks to every remote; call it off the UI thread.
#[no_mangle]
pub unsafe extern "C" fn xtxp_merge_now(b: *mut XtxpBridge, err: *mut *mut c_char) -> c_int {
    guard(err, -1, || {
        (*b).0.merge_now().map_err(|e| e.to_string())?;
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_add_remote(b: *mut XtxpBridge, address: *const c_char, err: *mut *mut c_char) -> c_int {
    guard(err, -1, || {
        (*b).0
            .add_remote(text(address).ok_or("address not UTF-8")?)
            .map_err(|e| e.to_string())?;
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn xtxp_remove_remote(b: *mut XtxpBridge, address: *const c_char) -> c_int {
    guard(std::ptr::null_mut(), -1, || {
        (*b).0
            .remove_remote(text(address).ok_or("address not UTF-8")?)
            .map_err(|e| e.to_string())?;
        Ok(0)
    })
}

/// Writes anything not yet on disk; call it every couple of seconds and on close.
#[no_mangle]
pub unsafe extern "C" fn xtxp_flush(b: *mut XtxpBridge) -> c_int {
    guard(std::ptr::null_mut(), -1, || {
        (*b).0.flush_if_dirty().map_err(|e| e.to_string())?;
        Ok(0)
    })
}

/// Starts an empty session from `svg` (tests and tools).
#[no_mangle]
pub unsafe extern "C" fn xtxp_seed(b: *mut XtxpBridge, svg: *const c_char) -> c_int {
    guard(std::ptr::null_mut(), -1, || {
        (*b).0
            .seed(text(svg).ok_or("svg not UTF-8")?)
            .map_err(|e| e.to_string())?;
        Ok(0)
    })
}
