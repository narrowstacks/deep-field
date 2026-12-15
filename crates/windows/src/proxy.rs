//! The proxy Windows names for the current user (Settings > Network > Proxy, or Internet Options),
//! for Live Earth's downloads. Only a fixed proxy is read: a PAC script or "automatically detect"
//! would need WinHTTP's per-URL resolver, so both are skipped (a fixed proxy set beside them is
//! used regardless), and a network that relies on them still needs the HTTPS_PROXY environment
//! variable. The bypass list is ignored too.

use windows::core::PWSTR;
use windows::Win32::Foundation::{GlobalFree, HGLOBAL};
use windows::Win32::Networking::WinHttp::{WinHttpGetIEProxyConfigForCurrentUser, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG};

/// The fixed proxy ("host:port") for HTTPS, or None when there is none.
pub fn system_proxy() -> Option<String> {
    let mut cfg = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // SAFETY: cfg is a valid out struct; the strings it returns are ours to free with GlobalFree.
    unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut cfg).ok()? };
    let proxy = take(cfg.lpszProxy);
    take(cfg.lpszAutoConfigUrl);
    take(cfg.lpszProxyBypass);
    pick_https(&proxy?)
}

/// A WinHTTP string as a String, freed.
fn take(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: WinHTTP returns a NUL-terminated string allocated with GlobalAlloc.
    let s = unsafe { p.to_string().ok() };
    unsafe {
        let _ = GlobalFree(Some(HGLOBAL(p.0 as _)));
    }
    s
}

/// The HTTPS proxy of WinHTTP's proxy string, which is either one "host:port" for every scheme or
/// a list such as "http=a:80;https=b:443;ftp=c:21".
pub fn pick_https(list: &str) -> Option<String> {
    let list = list.trim();
    if list.is_empty() {
        return None;
    }
    if !list.contains('=') {
        // a bare entry may also be separated by ';' or spaces; the first is used
        return list.split([';', ' ']).find(|e| !e.is_empty()).map(str::to_string);
    }
    list.split([';', ' '])
        .find_map(|e| e.get(..6).filter(|p| p.eq_ignore_ascii_case("https=")).map(|_| &e[6..]))
        .filter(|e| !e.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::pick_https;

    #[test]
    fn picks_the_https_entry() {
        assert_eq!(pick_https("proxy.corp:8080").as_deref(), Some("proxy.corp:8080"));
        assert_eq!(pick_https("http=a:80;https=b:443;ftp=c:21").as_deref(), Some("b:443"));
        assert_eq!(pick_https("http=a:80;ftp=c:21"), None);
        assert_eq!(pick_https("HTTP=a:80;HTTPS=b:443").as_deref(), Some("b:443"));
        assert_eq!(pick_https("  "), None);
    }
}
