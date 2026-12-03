//! The HTTP client the core's download stores fetch through (the live feeds' and the past
//! clouds'): a plain GET with a generic User-Agent, so requests carry nothing about the user.

use std::time::Duration;

use deepfield_core::fetch::{Fetch, FetchError};

/// The User-Agent every request sends: the app's name and nothing else.
pub const USER_AGENT: &str = "DeepField";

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
    let agent = ureq::AgentBuilder::new().timeout(timeout).user_agent(USER_AGENT).build();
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
