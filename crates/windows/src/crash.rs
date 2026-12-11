//! A hard crash of the wallpaper (an access violation in a driver, a stack overflow, any exception
//! nothing handles) runs no Rust code, and Explorer would keep our last frame behind the icons
//! until the desktop repaints. An unhandled-exception filter does the least it can there and lets
//! Windows go on with the crash as before (its error report, a dump if the user set one up):
//!
//! - It adds the exception and the module it happened in to this run's record
//!   (`deepfield_desktop::unclean_exit`), which the next launch reports.
//! - It starts this program again as a helper (`RESTORE_FLAG`) that waits for this process to end,
//!   then sets the desktop picture again if a frame was left behind the icons (the record says,
//!   with the state at the moment of the crash added). Setting it from inside the crashing process
//!   wouldn't do: our windows still cover the desktop until the process ends,
//!   hiding them means sending messages to a thread that may be the one that crashed, and the
//!   desktop picture's COM calls aren't safe in a process a driver may have left broken.
//!
//! The filter itself only sets an event and waits a few seconds at most: the crashed thread may
//! have no stack left, and a lock the crash left held mustn't hang the process. A thread started
//! at install does the work, on buffers made then. It still relies on the process heap and the
//! loader lock inside CreateFileW and CreateProcessW, so a crash that broke those can lose the
//! crash line or the helper; the record, left in place, still tells the next launch, which also
//! sets the desktop picture again. The log is skipped, since its writer takes a lock. An abort
//! (`__fastfail`) runs no filter at all; the record covers it the same way.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::OnceLock;

use deepfield_desktop::unclean_exit;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, HANDLE, HMODULE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, WriteFile, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_ALWAYS,
};
use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateProcessW, OpenProcess, SetEvent, WaitForSingleObject, INFINITE, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW,
};

/// `deepfield-wallpaper --restore-desktop-after PID`: the helper the filter starts.
pub const RESTORE_FLAG: &str = "--restore-desktop-after";

/// How long the filter waits for the crash thread's work before letting the crash go on.
const FILTER_WAIT_MS: u32 = 5_000;

/// The filter's EXCEPTION_CONTINUE_SEARCH: Windows handles the crash as it would without us.
const CONTINUE_SEARCH: i32 = 0;

/// This run's record, as a NUL-terminated wide path.
static RECORD: OnceLock<Vec<u16>> = OnceLock::new();
/// The helper's command line, NUL-terminated and writable as CreateProcessW wants it (its address).
static HELPER: OnceLock<usize> = OnceLock::new();
/// The events that wake the crash thread and that it sets when done (their handles).
static WAKE: OnceLock<(usize, usize)> = OnceLock::new();
/// The filter that was installed before ours (the C runtime's), called after ours.
static PREVIOUS: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();
/// Set by the first crash, so a second one on another thread meanwhile doesn't do it all again.
static CRASHED: AtomicBool = AtomicBool::new(false);
static CODE: AtomicU32 = AtomicU32::new(0);
static ADDRESS: AtomicUsize = AtomicUsize::new(0);

/// Installs the filter for the wallpaper process, with `record` its unclean-exit record, and
/// starts the thread that does its work.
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
    let events = unsafe {
        CreateEventW(None, true, false, PCWSTR::null()).and_then(|wake| Ok((wake, CreateEventW(None, true, false, PCWSTR::null())?)))
    };
    let (wake, done) = match events {
        Ok((wake, done)) => (wake.0 as usize, done.0 as usize),
        Err(e) => {
            log_warn!("a crash won't be recorded in detail or put the desktop picture back: {e}");
            return;
        }
    };
    let started = std::thread::Builder::new().name("deepfield-crash".into()).stack_size(256 << 10).spawn(move || unsafe {
        if WaitForSingleObject(HANDLE(wake as _), INFINITE) == WAIT_OBJECT_0 {
            record_crash();
            start_helper();
            let _ = SetEvent(HANDLE(done as _));
        }
    });
    if let Err(e) = started {
        log_warn!("a crash won't be recorded in detail or put the desktop picture back: {e}");
        return;
    }
    let _ = WAKE.set((wake, done));
    let previous = unsafe { SetUnhandledExceptionFilter(Some(filter)) };
    let _ = PREVIOUS.set(previous);
}

/// Sets an event and waits: little enough for the few kilobytes a stack overflow leaves (Rust's
/// runtime reserves them with SetThreadStackGuarantee on the threads it starts).
unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
    if !CRASHED.swap(true, Ordering::SeqCst) {
        if let Some(e) = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) {
            CODE.store(e.ExceptionCode.0 as u32, Ordering::SeqCst);
            ADDRESS.store(e.ExceptionAddress as usize, Ordering::SeqCst);
        }
        if let Some(&(wake, done)) = WAKE.get() {
            if SetEvent(HANDLE(wake as _)).is_ok() {
                let _ = WaitForSingleObject(HANDLE(done as _), FILTER_WAIT_MS);
            }
        }
    }
    match PREVIOUS.get().copied().flatten() {
        Some(previous) => previous(info),
        None => CONTINUE_SEARCH,
    }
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
    let n = unclean_exit::crash_line(CODE.load(Ordering::SeqCst), &name[..len.min(name.len())], address, offset, &mut line);
    let opened = CreateFileW(PCWSTR(path.as_ptr()), FILE_APPEND_DATA.0, FILE_SHARE_READ, None, OPEN_ALWAYS,
                             FILE_ATTRIBUTE_NORMAL, HANDLE::default());
    // Whether a frame is behind the icons right now, which the loop's line may be a pass behind
    // on; the record's last such line counts. Both are static strings, so no heap.
    let state = if crate::wallpaper::restore_owed() { unclean_exit::SHOWING } else { unclean_exit::NOT_SHOWING };
    if let Ok(file) = opened {
        let mut written = 0u32;
        let _ = WriteFile(file, Some(&line[..n]), Some(&mut written), None);
        let _ = WriteFile(file, Some(state.as_bytes()), Some(&mut written), None);
        let _ = WriteFile(file, Some(b"\n"), Some(&mut written), None);
        let _ = CloseHandle(file);
    }
}

/// Starts the helper that sets the desktop picture again once this process has ended. False when
/// it couldn't be started.
unsafe fn start_helper() -> bool {
    let Some(&line) = HELPER.get() else { return false };
    let startup = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    let made = CreateProcessW(PCWSTR::null(), PWSTR(line as *mut u16), None, None, false, PROCESS_CREATION_FLAGS(0), None,
                              PCWSTR::null(), &startup, &mut started);
    if made.is_ok() {
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
    }
    made.is_ok()
}

/// Starts the crash filter's helper outside a crash: the tray's thread ending a process whose
/// loop is stuck (`wallpaper::quit_stuck_loop`), whose windows only go once the process does.
/// False when it couldn't be started (or the filter was never installed). Not while a crash is
/// being handled, as both would use the helper's one command line buffer.
pub fn start_restore_helper() -> bool {
    !CRASHED.load(Ordering::SeqCst) && unsafe { start_helper() }
}

/// The helper: waits for the crashed process `pid` to end, so its windows are gone, then sets the
/// desktop picture again as the user has it if a frame was left behind the icons, and notes in the
/// record what it did. It waits as long as it takes (Windows' error report can hold the process open), as
/// an idle helper costs nothing, and only a process seen to end counts: setting the picture while
/// our windows still cover it would leave the last frame behind them.
pub fn restore_after(pid: u32) {
    let ended = unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(process) => {
                let waited = WaitForSingleObject(process, INFINITE);
                let _ = CloseHandle(process);
                waited == WAIT_OBJECT_0
            }
            // no process has that id: it ended before the helper could open it
            Err(e) => e.code() == ERROR_INVALID_PARAMETER.to_hresult(),
        }
    };
    let record = unclean_exit::path();
    let note = if !ended {
        unclean_exit::HELPER_COULDNT_WAIT
    } else if unclean_exit::read(&record).is_some_and(|r| r.showing) {
        crate::desktop_picture::restore();
        unclean_exit::HELPER_RESTORED
    } else {
        unclean_exit::HELPER_LEFT_ALONE
    };
    unclean_exit::append(&record, note);
}

/// `DEEPFIELD_TEST_CRASH`: crashes the wallpaper on purpose, to try the filter (CI does).
/// "overflow" overflows the stack; anything else writes to an address nothing is mapped at.
pub fn crash_now(how: &str) {
    log_warn!("crashing on purpose (DEEPFIELD_TEST_CRASH={how})");
    if how == "overflow" {
        std::hint::black_box(overflow(0));
    } else {
        unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>().wrapping_add(4), 1) };
    }
}

/// Recurses with a 64 KB frame each time until the stack runs out.
#[inline(never)]
fn overflow(depth: u64) -> u64 {
    if depth == u64::MAX {
        return 0;
    }
    let frame = std::hint::black_box([depth as u8; 64 << 10]);
    overflow(depth + 1).wrapping_add(frame[0] as u64)
}
