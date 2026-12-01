//! The command line's parser, help and completion scripts for the Mac (deepfield_core::cli).
//! Arguments cross as JSON lists of strings; a call that can fail returns {"error": message}.

use std::ffi::c_char;

use deepfield_core::cli::{self, args, Output, ParsedArgs, Platform, Route};
use serde_json::{json, Value};

use crate::{arg, out};

fn strings(list: *const c_char) -> Option<Vec<String>> {
    serde_json::from_str(unsafe { arg(list) }?).ok()
}

fn output(o: Output) -> Value {
    json!({ "out": o.out, "err": o.err, "code": o.code })
}

/// What `deepfield ARGS` does before a command's own code: {"out", "err", "code"} when that's
/// all (help, the version, a completion script, an unknown command), or {"run": name,
/// "service": bool} for the app to run.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_route(args_json: *const c_char, version: *const c_char) -> *mut c_char {
    let (Some(list), Some(version)) = (strings(args_json), arg(version)) else { return std::ptr::null_mut() };
    out(Some(match cli::route(&list, Platform::Mac, version, None) {
        Route::Done(o) => output(o),
        Route::Run { name, service } => json!({ "run": name, "service": service }),
    }.to_string()))
}

/// Whether `name` is one of the commands.
///
/// # Safety
/// `name` is a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn df_cli_is_command(name: *const c_char) -> bool {
    arg(name).is_some_and(cli::commands::is_command)
}

/// One command's options: {"positional": [...], "options": {name: last value}, "all": {name:
/// [values]}, "flags": [...]}, `values` naming the options that take a value and `flags` the bare
/// ones.
///
/// # Safety
/// All three are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_parse(args_json: *const c_char, values_json: *const c_char, flags_json: *const c_char) -> *mut c_char {
    let (Some(list), Some(values), Some(flags)) = (strings(args_json), strings(values_json), strings(flags_json)) else {
        return std::ptr::null_mut();
    };
    let values: Vec<&str> = values.iter().map(String::as_str).collect();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    out(Some(match ParsedArgs::new(&list, &values, &flags) {
        Ok(a) => json!({ "positional": a.positional, "options": a.options, "all": a.all, "flags": a.flags }),
        Err(e) => json!({ "error": e }),
    }.to_string()))
}

/// {} when `text`, the value given for `option`, is a number (`whole`: a whole one), or the error
/// to print. It only checks: the number itself would come back through Foundation's JSON reader,
/// which rounds 17-digit values, so Swift reads the text itself.
///
/// # Safety
/// Both are NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn df_cli_number(option: *const c_char, text: *const c_char, whole: bool) -> *mut c_char {
    let (Some(option), Some(text)) = (arg(option), arg(text)) else { return std::ptr::null_mut() };
    let r = if whole { args::whole_number(option, text).map(|_| ()) } else { args::number(option, text).map(|_| ()) };
    out(Some(match r {
        Ok(()) => json!({}),
        Err(e) => json!({ "error": e }),
    }.to_string()))
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use super::*;

    fn call(f: impl FnOnce() -> *mut c_char) -> Option<Value> {
        let s = f();
        (!s.is_null()).then(|| {
            let text = unsafe { CStr::from_ptr(s) }.to_str().unwrap().to_owned();
            unsafe { crate::df_string_free(s) };
            serde_json::from_str(&text).unwrap()
        })
    }

    #[test]
    fn routes_parses_and_reads_numbers() {
        let text = |a: &str| CString::new(a).unwrap();
        let v = text("1.2.3");
        let (help_args, set_args, bad_json) = (text(r#"["help","--commands"]"#), text(r#"["set","bloom=1"]"#), text("nope"));
        let help = call(|| unsafe { df_cli_route(help_args.as_ptr(), v.as_ptr()) }).unwrap();
        assert!(help["out"].as_str().unwrap().starts_with("status:") && help["code"] == 0);
        let run = call(|| unsafe { df_cli_route(set_args.as_ptr(), v.as_ptr()) }).unwrap();
        assert_eq!(run, json!({ "run": "set", "service": true }));
        assert!(call(|| unsafe { df_cli_route(bad_json.as_ptr(), v.as_ptr()) }).is_none());
        let (render, dash_h) = (text("render"), text("-h"));
        assert!(unsafe { df_cli_is_command(render.as_ptr()) } && !unsafe { df_cli_is_command(dash_h.as_ptr()) });

        let (list, values, flags) = (text(r#"["a","--fps=2","--demo","x","--demo","y","--loop"]"#), text(r#"["--fps","--demo"]"#),
                                     text(r#"["--loop"]"#));
        let parsed = call(|| unsafe { df_cli_parse(list.as_ptr(), values.as_ptr(), flags.as_ptr()) }).unwrap();
        assert_eq!(parsed["positional"], json!(["a"]));
        assert_eq!(parsed["options"]["--demo"], "y");
        assert_eq!(parsed["all"]["--demo"], json!(["x", "y"]));
        assert_eq!(parsed["flags"], json!(["--loop"]));
        let (x, none) = (text(r#"["--x"]"#), text("[]"));
        let bad = call(|| unsafe { df_cli_parse(x.as_ptr(), none.as_ptr(), none.as_ptr()) }).unwrap();
        assert_eq!(bad["error"], "unknown option --x");

        let (fps, hex, half, long) = (text("--fps"), text("0x10"), text("1.5"), text("0.013448320764660961"));
        assert_eq!(call(|| unsafe { df_cli_number(fps.as_ptr(), hex.as_ptr(), false) }).unwrap(), json!({}));
        // only checked: 17 significant digits pass, and Swift reads the text itself
        assert_eq!(call(|| unsafe { df_cli_number(fps.as_ptr(), long.as_ptr(), false) }).unwrap(), json!({}));
        let e = call(|| unsafe { df_cli_number(fps.as_ptr(), half.as_ptr(), true) }).unwrap();
        assert_eq!(e["error"], "--fps takes a whole number, got \u{201C}1.5\u{201D}");
    }
}
