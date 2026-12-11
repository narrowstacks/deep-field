//! The HTTP client the core's download stores fetch through (the live feeds' and the past
//! clouds'): a plain GET with a generic User-Agent, so requests carry nothing about the user.

use std::sync::OnceLock;
use std::time::Duration;

use deepfield_core::fetch::{Fetch, FetchError};

/// The User-Agent every request sends: the app's name and nothing else.
pub const USER_AGENT: &str = "DeepField";

/// The proxy the operating system names ("host:port"), set once at startup by the app from
/// `Host::system_proxy`. The environment's proxy variables win over it, since a person who set one
/// meant it (`proxy_for`).
static SYSTEM_PROXY: OnceLock<String> = OnceLock::new();

/// Records the operating system's proxy for every later download; the first call counts.
pub fn set_system_proxy(proxy: Option<String>) {
    if let Some(p) = proxy.filter(|p| !p.trim().is_empty()) {
        let _ = SYSTEM_PROXY.set(p);
    }
}

/// The proxy for `url`: the environment's (HTTPS_PROXY for https, HTTP_PROXY for http, either
/// falling back to ALL_PROXY, unless NO_PROXY lists the host), else the operating system's. ureq 2
/// has no NO_PROXY, which is why this is done here and not by its `proxy-from-env`.
fn proxy_for(url: &str, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    let get = |k: &str| env(k).or_else(|| env(&k.to_lowercase())).filter(|v| !v.trim().is_empty());
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split(']').next()?.trim_start_matches('[') } else { host.split(':').next()? };
    let excluded = get("NO_PROXY").is_some_and(|list| {
        list.split(',').map(|e| e.trim().trim_start_matches("*.").trim_start_matches('.')).any(|e| {
            e == "*" || (!e.is_empty() && (host.eq_ignore_ascii_case(e) || host.to_lowercase().ends_with(&format!(".{}", e.to_lowercase()))))
        })
    });
    if excluded {
        return None;
    }
    let own = if scheme.eq_ignore_ascii_case("https") { "HTTPS_PROXY" } else { "HTTP_PROXY" };
    get(own).or_else(|| get("ALL_PROXY")).or_else(|| SYSTEM_PROXY.get().cloned())
}

/// The stores' `Fetch`.
pub struct Http;

impl Fetch for Http {
    fn get(&self, url: &str, max_bytes: usize, timeout: f64) -> Result<Vec<u8>, FetchError> {
        download(url, Duration::from_secs_f64(timeout), max_bytes)
    }
}

/// A GET with a timeout; the body when the server answers 2xx and sends at most `max_bytes`.
/// A longer body is refused as soon as the limit is passed (or from its Content-Length), without
/// reading the rest.
pub fn download(url: &str, timeout: Duration, max_bytes: usize) -> Result<Vec<u8>, FetchError> {
    // TLS trusts the system's roots (ureq's `native-certs`), so a network that re-signs HTTPS with
    // its own root works once that root is installed. A proxy that doesn't parse is skipped, not
    // fatal.
    let mut builder = ureq::AgentBuilder::new().timeout(timeout).user_agent(USER_AGENT).try_proxy_from_env(false);
    if let Some(proxy) = proxy_for(url, |k| std::env::var(k).ok()).and_then(|p| ureq::Proxy::new(p).ok()) {
        builder = builder.proxy(proxy);
    }
    let agent = builder.build();
    let resp = agent.get(url).call().map_err(|e| FetchError::Failed(e.to_string()))?;
    if resp.header("Content-Length").and_then(|v| v.trim().parse::<u64>().ok()).is_some_and(|n| n > max_bytes as u64) {
        return Err(FetchError::TooLarge(max_bytes));
    }
    read_limited(resp.into_reader(), max_bytes)
}

/// Everything `reader` gives, or an error once it has given more than `max_bytes` (reading one
/// byte past the limit, no more).
pub fn read_limited(reader: impl std::io::Read, max_bytes: usize) -> Result<Vec<u8>, FetchError> {
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(reader, max_bytes as u64 + 1), &mut body)
        .map_err(|e| FetchError::Failed(e.to_string()))?;
    if body.len() > max_bytes {
        return Err(FetchError::TooLarge(max_bytes));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Never ends, and counts what was taken from it.
    struct Endless<'a>(&'a std::cell::Cell<usize>);
    impl Read for Endless<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            buf.fill(7);
            self.0.set(self.0.get() + buf.len());
            Ok(buf.len())
        }
    }

    #[test]
    fn a_body_over_the_limit_is_refused_without_reading_it_all() {
        let taken = std::cell::Cell::new(0);
        assert!(read_limited(Endless(&taken), 1000).is_err());
        // read_to_end reads in chunks, so allow some slack past the limit, but nothing unbounded
        assert!(taken.get() <= 1001 + 64 * 1024, "{}", taken.get());
    }

    #[test]
    fn the_proxy_follows_the_scheme_and_no_proxy() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|p| p.0 == k).map(|p| p.1.to_string())
        };
        let e = env(&[("HTTPS_PROXY", "p:1"), ("HTTP_PROXY", "q:2"), ("NO_PROXY", "localhost, .internal.example,10.0.0.1")]);
        assert_eq!(proxy_for("https://a.example/x", &e).as_deref(), Some("p:1"));
        assert_eq!(proxy_for("http://a.example/x", &e).as_deref(), Some("q:2"));
        assert_eq!(proxy_for("https://localhost:8080/x", &e), None);
        assert_eq!(proxy_for("https://feeds.internal.example/x", &e), None);
        assert_eq!(proxy_for("https://10.0.0.1/", &e), None);
        assert_eq!(proxy_for("https://notinternal.example/", &e).as_deref(), Some("p:1"));
        assert_eq!(proxy_for("https://a.example/", env(&[("all_proxy", "z:3")])).as_deref(), Some("z:3"));
        assert_eq!(proxy_for("https://a.example/", env(&[("NO_PROXY", "*"), ("ALL_PROXY", "z:3")])), None);
        assert_eq!(proxy_for("https://a.example/", env(&[])), None);
    }

    #[test]
    fn a_body_at_the_limit_passes() {
        assert_eq!(read_limited(&[1u8; 1000][..], 1000).unwrap().len(), 1000);
        assert!(read_limited(&[1u8; 1001][..], 1000).is_err());
        assert!(read_limited(&b""[..], 1000).unwrap().is_empty());
    }

    /// Serves one canned response on a loopback port and returns its URL.
    fn serve(head: &'static str, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut req = [0u8; 1024];
            let _ = s.read(&mut req);
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
        });
        url
    }

    #[test]
    fn download_refuses_an_announced_length_over_the_limit_and_reads_a_small_one() {
        let big = serve("HTTP/1.1 200 OK\r\nContent-Length: 5000\r\nConnection: close\r\n\r\n", vec![0; 10]);
        assert!(matches!(download(&big, Duration::from_secs(5), 1000), Err(FetchError::TooLarge(1000))));
        let ok = serve("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n", b"abcd".to_vec());
        assert_eq!(download(&ok, Duration::from_secs(5), 1000).unwrap(), b"abcd");
    }
}
