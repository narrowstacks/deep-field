//! A hard crash of the wallpaper (an access violation in a driver, a stack overflow, any exception
//! nothing handles) runs no Rust code, and Explorer would keep our last frame behind the icons
//! until the desktop repaints. An unhandled-exception filter does the least it can there and lets
//! Windows go on with the crash as before (its error report, a dump if the user set one up):
//!
//! - It adds the exception and the module it happened in to this run's record
//!   (`deepfield_desktop::unclean_exit`), which the next launch reports.
//! - It starts this program again as a helper (`RESTORE_FLAG`) that waits for this process to end,
//!   then sets the desktop picture again. Setting it from inside the crashing process wouldn't do:
//!   our windows still cover the desktop until the process ends, hiding them means sending
//!   messages to a thread that may be the one that crashed, and the desktop picture's COM calls
//!   aren't safe in a process whose heap or loader lock a driver may have left broken.
//!
//! The filter's work runs on a thread of its own, waited for a few seconds at most: the crashed
//! thread may have no stack left, and a lock the crash left held mustn't hang the process. Both
//! use only kernel calls on buffers made at startup, no heap and no locks; the log is skipped,
//! since its writer takes a lock. An abort (`__fastfail`) runs no filter at all; the record, left
//! in place, still tells the next launch, which also sets the desktop picture again.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::OnceLock;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, WriteFile, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_ALWAYS,
};
use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::Threading::{
    CreateProcessW, CreateThread, OpenProcess, WaitForSingleObject, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    PROCESS_SYNCHRONIZE, STARTUPINFOW, THREAD_CREATION_FLAGS,
};

/// `deepfield-wallpaper --restore-desktop-after PID`: the helper the filter starts.
pub const RESTORE_FLAG: &str = "--restore-desktop-after";

/// How long the filter waits for its work before letting the crash go on.
const FILTER_WAIT_MS: u32 = 5_000;

/// How long the helper waits for the crashed process to end. Windows' error report can hold it
/// open a while; after this the picture is set anyway.
const HELPER_WAIT_MS: u32 = 60_000;

/// The filter's EXCEPTION_CONTINUE_SEARCH: Windows handles the crash as it would without us.
const CONTINUE_SEARCH: i32 = 0;

/// This run's record, as a NUL-terminated wide path.
static RECORD: OnceLock<Vec<u16>> = OnceLock::new();
/// The helper's command line, NUL-terminated and writable as CreateProcessW wants it (its address).
static HELPER: OnceLock<usize> = OnceLock::new();
/// The filter that was installed before ours (the C runtime's), called after ours.
static PREVIOUS: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();
/// Set by the first crash, so a second one on another thread meanwhile doesn't do it all again.
static CRASHED: AtomicBool = AtomicBool::new(false);
static CODE: AtomicU32 = AtomicU32::new(0);
static ADDRESS: AtomicUsize = AtomicUsize::new(0);

/// Installs the filter for the wallpaper process, with `record` its unclean-exit record.
pub fn install(record: &Path) {
    let _ = RECORD.set(record.as_os_str().encode_wide().chain([0]).collect());
    match std::env::current_exe() {
        Ok(exe) => {
            let mut line: Vec<u16> = "\"".encode_utf16().collect();
            line.extend(exe.as_os_str().encode_wide());
            line.extend(format!("\" {RESTORE_FLAG} {}", std::process::id()).encode_utf16().chain([0]));
            let _ = HELPER.set(line.leak().as_mut_ptr() as usize);
        }
        Err(e) => log_warn!("a crash won't put the desktop picture back: {e}"),
    }
    let previous = unsafe { SetUnhandledExceptionFilter(Some(filter)) };
    let _ = PREVIOUS.set(previous);
}

unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    if !CRASHED.swap(true, Ordering::SeqCst) {
        if let Some(e) = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) {
            CODE.store(e.ExceptionCode.0 as u32, Ordering::SeqCst);
            ADDRESS.store(e.ExceptionAddress as usize, Ordering::SeqCst);
        }
        // A stack overflow leaves this thread a few kilobytes (Rust's runtime reserves them with
        // SetThreadStackGuarantee), not enough for CreateProcessW, so the work gets a fresh stack.
        match CreateThread(None, 256 << 10, Some(after_crash), None, THREAD_CREATION_FLAGS(0), None) {
            Ok(t) => {
                let _ = WaitForSingleObject(t, FILTER_WAIT_MS);
                let _ = CloseHandle(t);
            }
            Err(_) => {
                after_crash(std::ptr::null_mut());
            }
        }
    }
    match PREVIOUS.get().copied().flatten() {
        Some(previous) => previous(info),
        None => CONTINUE_SEARCH,
    }
}

unsafe extern "system" fn after_crash(_: *mut c_void) -> u32 {
    record_crash();
    start_helper();
    0
}

/// Adds the crash to this run's record (`unclean_exit::crash_line`).
unsafe fn record_crash() {
    let Some(path) = RECORD.get() else { return };
    let address = ADDRESS.load(Ordering::SeqCst);
    let mut module = HMODULE::default();
    let mut name = [0u16; 260];
    let mut len = 0;
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    if GetModuleHandleExW(flags, PCWSTR(address as *const u16), &mut module).is_ok() {
        len = GetModuleFileNameW(module, &mut name) as usize;
    }
    let offset = address.wrapping_sub(module.0 as usize);
    let mut line = [0u8; 200];
    let n = deepfield_desktop::unclean_exit::crash_line(CODE.load(Ordering::SeqCst), &name[..len.min(name.len())], address,
                                                         offset, &mut line);
    let opened = CreateFileW(PCWSTR(path.as_ptr()), FILE_APPEND_DATA.0, FILE_SHARE_READ, None, OPEN_ALWAYS,
                             FILE_ATTRIBUTE_NORMAL, HANDLE::default());
    if let Ok(file) = opened {
        let mut written = 0u32;
        let _ = WriteFile(file, Some(&line[..n]), Some(&mut written), None);
        let _ = CloseHandle(file);
    }
}

/// Starts the helper that sets the desktop picture again once this process has ended.
unsafe fn start_helper() {
    let Some(&line) = HELPER.get() else { return };
    let startup = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    let made = CreateProcessW(PCWSTR::null(), PWSTR(line as *mut u16), None, None, false, PROCESS_CREATION_FLAGS(0), None,
                              PCWSTR::null(), &startup, &mut started);
    if made.is_ok() {
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
    }
}

/// The helper: waits for the crashed process `pid` to end, so its windows are gone, then sets the
/// desktop picture again as the user has it.
pub fn restore_after(pid: u32) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(process, HELPER_WAIT_MS);
            let _ = CloseHandle(process);
        }
    }
    crate::desktop_picture::restore();
}
