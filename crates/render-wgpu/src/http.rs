//! The HTTP client the core's download stores fetch through (the live feeds' and the past
//! clouds'): a plain GET with a generic User-Agent, so requests carry nothing about the user.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use deepfield_core::fetch::{Fetch, FetchError};

/// The User-Agent every request sends: the app's name and nothing else.
pub const USER_AGENT: &str = "DeepField";

/// Asks the operating system for its proxy ("host:port"); the app registers one at startup
/// (`Host::system_proxy`). It is asked on every download, not once, so a proxy changed in
/// Settings during a days-long wallpaper run is followed. The environment's proxy variables win
/// over it, since a person who set one meant it (`proxy_for`).
static SYSTEM_PROXY: OnceLock<Box<dyn Fn() -> Option<String> + Send + Sync>> = OnceLock::new();

/// Registers the system proxy lookup for every later download; the first call counts.
pub fn set_system_proxy_resolver(resolver: impl Fn() -> Option<String> + Send + Sync + 'static) {
    let _ = SYSTEM_PROXY.set(Box::new(resolver));
}

/// The TLS settings every download shares: the bundled web roots plus the system's, so a
/// network's own root certificate works once installed, and nothing that worked before breaks if
/// the system store is empty or can't be read (rustls-native-certs reads only what Windows has
/// loaded so far, which can lack a public root it would fetch on first use).
fn tls_config() -> ureq::tls::TlsConfig {
    static CONFIG: OnceLock<ureq::tls::TlsConfig> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let native = rustls_native_certs::load_native_certs().unwrap_or_else(|e| {
                deepfield_core::log_warn!("loading the system root certificates: {e}");
                Vec::new()
            });
            // counted here only for the log: ureq skips a certificate that doesn't parse the same
            // way, and the rest still count
            let (added, skipped) = rustls::RootCertStore::empty().add_parsable_certificates(native.iter().cloned());
            if skipped > 0 {
                deepfield_core::log_warn!("{skipped} system root certificates could not be read ({added} added)");
            }
            let roots = webpki_root_certs::TLS_SERVER_ROOT_CERTS
                .iter()
                .chain(native.iter())
                .map(|der| ureq::tls::Certificate::from_der(der.as_ref()).to_owned());
            // ring, not ureq's default aws-lc-rs, which needs a C toolchain and assembler for
            // every target the release cross-compiles (rustls deprecates ring's provider only for
            // lacking post-quantum key exchange, which the public feeds don't offer anyway)
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::from(roots))
                .unversioned_rustls_crypto_provider(provider)
                .build()
        })
        .clone()
}

/// The proxy for `url` as the environment and system name it, unchecked: the environment's
/// (HTTPS_PROXY for https, HTTP_PROXY for http, either falling back to ALL_PROXY, unless
/// NO_PROXY lists the host), else `system`'s. Done here rather than by ureq's `Proxy::try_from_env`,
/// which knows nothing of the system proxy.
fn proxy_for(url: &str, env: impl Fn(&str) -> Option<String>, system: impl Fn() -> Option<String>) -> Option<(String, String)> {
    let get = |k: &str| {
        let nonempty = |v: String| (!v.trim().is_empty()).then_some(v);
        env(k).and_then(nonempty).or_else(|| env(&k.to_lowercase()).and_then(nonempty))
    };
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split(']').next()?.trim_start_matches('[') } else { host.split(':').next()? };
    let host = host.to_lowercase();
    let excluded = get("NO_PROXY").is_some_and(|list| {
        list.split(',').any(|e| {
            let e = e.trim().to_lowercase();
            // an entry may carry a port ("host:443"); the host alone is matched
            let e = match e.rsplit_once(':') {
                Some((h, port)) if !h.contains(':') && port.chars().all(|c| c.is_ascii_digit()) => h.to_string(),
                _ => e,
            };
            let e = e.trim_start_matches("*.").trim_start_matches('.');
            e == "*" || (!e.is_empty() && (host == e || host.ends_with(&format!(".{e}"))))
        })
    });
    if excluded {
        return None;
    }
    let own = if scheme.eq_ignore_ascii_case("https") { "HTTPS_PROXY" } else { "HTTP_PROXY" };
    [own, "ALL_PROXY"]
        .iter()
        .find_map(|k| get(k).map(|v| (k.to_string(), v)))
        .or_else(|| system().map(|v| ("the system proxy".to_string(), v)))
}

/// A proxy value ureq can use: the scheme lowercased, and `https://` read as `http://` (a proxy
/// reached over plain HTTP that tunnels with CONNECT is what that nearly always means). SOCKS
/// proxies are refused, since ureq's socks support is off.
fn usable_proxy(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let (scheme, rest) = match raw.split_once("://") {
        Some((s, r)) => (s.to_lowercase(), r),
        None => ("http".to_string(), raw),
    };
    if scheme.starts_with("socks") {
        return Err("SOCKS proxies are not supported".into());
    }
    let scheme = if scheme == "https" { "http".to_string() } else { scheme };
    let fixed = format!("{scheme}://{rest}");
    match ureq::Proxy::new(&fixed) {
        Ok(_) => Ok(fixed),
        Err(e) => Err(e.to_string()),
    }
}

/// The proxy to download `url` through, if any; a proxy that can't be used is logged once and
/// skipped, so the download goes direct as it did before proxies were read.
fn proxy_to_use(url: &str) -> Option<ureq::Proxy> {
    static WARNED: OnceLock<()> = OnceLock::new();
    let system = || SYSTEM_PROXY.get().and_then(|f| f());
    let (from, raw) = proxy_for(url, |k| std::env::var(k).ok(), system)?;
    match usable_proxy(&raw).and_then(|p| ureq::Proxy::new(&p).map_err(|e| e.to_string())) {
        Ok(p) => Some(p),
        Err(why) => {
            if WARNED.set(()).is_ok() {
                deepfield_core::log_warn!("ignoring the proxy from {from}: {why}");
            }
            None
        }
    }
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
    // the proxy is always set, None included, since ureq would otherwise read the environment's
    // itself
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(USER_AGENT)
        .proxy(proxy_to_use(url))
        .tls_config(tls_config())
        .build()
        .into();
    let resp = agent.get(url).call().map_err(|e| FetchError::Failed(e.to_string()))?;
    let announced = resp.headers().get("Content-Length").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok());
    if announced.is_some_and(|n| n > max_bytes as u64) {
        return Err(FetchError::TooLarge(max_bytes));
    }
    read_limited(resp.into_body().into_reader(), max_bytes)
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
        let none = || None;
        let pick = |url: &str, e: &dyn Fn(&str) -> Option<String>| proxy_for(url, e, none).map(|p| p.1);
        let e = env(&[("HTTPS_PROXY", "p:1"), ("HTTP_PROXY", "q:2"), ("NO_PROXY", "localhost:443, .internal.example,10.0.0.1")]);
        assert_eq!(pick("https://a.example/x", &e).as_deref(), Some("p:1"));
        assert_eq!(pick("http://a.example/x", &e).as_deref(), Some("q:2"));
        assert_eq!(pick("https://localhost:8080/x", &e), None);
        assert_eq!(pick("https://feeds.internal.example/x", &e), None);
        assert_eq!(pick("https://10.0.0.1/", &e), None);
        assert_eq!(pick("https://notinternal.example/", &e).as_deref(), Some("p:1"));
        assert_eq!(pick("https://a.example/", &env(&[("all_proxy", "z:3")])).as_deref(), Some("z:3"));
        assert_eq!(pick("https://a.example/", &env(&[("NO_PROXY", "*"), ("ALL_PROXY", "z:3")])), None);
        assert_eq!(pick("https://a.example/", &env(&[])), None);
        // an empty upper-case variable doesn't hide a set lower-case one
        let e = env(&[("NO_PROXY", ""), ("no_proxy", "a.example"), ("HTTPS_PROXY", "p:1")]);
        assert_eq!(pick("https://a.example/", &e), None);
        // the system's proxy is the last resort
        assert_eq!(proxy_for("https://a.example/", env(&[]), || Some("s:9".into())).map(|p| p.1).as_deref(), Some("s:9"));
    }

    #[test]
    fn proxy_values_are_made_usable_or_refused() {
        assert_eq!(usable_proxy("p:1").unwrap(), "http://p:1");
        assert_eq!(usable_proxy("HTTP://p:1").unwrap(), "http://p:1");
        assert_eq!(usable_proxy("https://proxy:443").unwrap(), "http://proxy:443");
        assert!(usable_proxy("socks5://p:1080").is_err());
        assert!(usable_proxy("SOCKS5h://p:1080").is_err());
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
