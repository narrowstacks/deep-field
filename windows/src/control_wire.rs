//! The control pipe's framing, apart from the pipe: one JSON line each way. Kept free of Win32 so
//! it is tested on every platform; `control` owns the pipe and calls these.

use std::io::BufRead;

use serde::de::DeserializeOwned;
use serde_json::Value;

/// The first line of `reader` as a request. The error is the text of the reply the client gets:
/// the read failed (including bytes that aren't UTF-8), or the line isn't a request. One
/// connection carries one request, so anything after the first line is left unread.
pub fn read_request<T: DeserializeOwned>(reader: &mut impl BufRead) -> Result<T, String> {
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str::<T>(&line).map_err(|e| format!("bad request: {e}"))
}

/// A reply line as the command sees it: the reply itself, or the message of an `error` reply.
pub fn parse_reply(line: &str) -> Result<Value, String> {
    match serde_json::from_str::<Value>(line) {
        Ok(v) => match v.get("error").and_then(Value::as_str) {
            Some(e) => Err(e.to_string()),
            None => Ok(v),
        },
        Err(_) => Err("Deep Field gave an answer this command doesn't understand".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::io::{BufReader, Read};

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(tag = "op", rename_all = "camelCase")]
    enum Req {
        Status,
        Pause { paused: bool },
        Note { text: String },
    }

    /// Hands out at most `n` bytes per read, the way a pipe delivers a message in pieces.
    struct Trickle<'a>(&'a [u8], usize);
    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.1.min(buf.len()).min(self.0.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    fn read(bytes: &[u8]) -> Result<Req, String> {
        read_request(&mut BufReader::new(bytes))
    }

    #[test]
    fn a_line_is_a_request() {
        assert_eq!(read(b"{\"op\":\"status\"}\n"), Ok(Req::Status));
        assert_eq!(read(b"{\"op\":\"pause\",\"paused\":true}\r\n"), Ok(Req::Pause { paused: true }));
        // a writer that closes before ending the line is still understood
        assert_eq!(read(b"{\"op\":\"status\"}"), Ok(Req::Status));
    }

    #[test]
    fn pieces_of_a_message_are_put_together() {
        let msg = b"{\"op\":\"note\",\"text\":\"hello there\"}\n";
        for n in [1, 2, 7, msg.len() - 1, msg.len()] {
            let mut r = BufReader::with_capacity(4, Trickle(msg, n));
            assert_eq!(read_request::<Req>(&mut r), Ok(Req::Note { text: "hello there".into() }), "{n} bytes at a time");
        }
        // cut off before the end of the JSON: an error reply, not a hang or a guess
        assert!(read(b"{\"op\":\"note\",\"te").unwrap_err().starts_with("bad request:"));
    }

    #[test]
    fn only_the_first_line_is_read() {
        let mut r = BufReader::new(&b"{\"op\":\"status\"}\n{\"op\":\"pause\",\"paused\":true}\n"[..]);
        assert_eq!(read_request::<Req>(&mut r), Ok(Req::Status));
        let mut rest = String::new();
        std::io::BufRead::read_line(&mut r, &mut rest).unwrap();
        assert_eq!(rest, "{\"op\":\"pause\",\"paused\":true}\n");
    }

    #[test]
    fn empty_and_malformed_lines_are_errors() {
        for bad in [&b""[..], b"\n", b"\r\n", b"   \n", b"not json\n", b"{}\n", b"{\"op\":\"nope\"}\n", b"[1]\n", b"{\"op\":\"status\"} x\n"] {
            let e = read(bad).unwrap_err();
            assert!(e.starts_with("bad request:"), "{:?}: {e}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn bytes_that_are_not_utf8_are_an_error() {
        let e = read(b"{\"op\":\"note\",\"text\":\"\xff\xfe\"}\n").unwrap_err();
        assert!(e.contains("UTF-8"), "{e}");
        assert!(!e.starts_with("bad request:"), "a read failure, not a parse failure: {e}");
    }

    #[test]
    fn long_lines_are_read_whole() {
        // a settings payload is tens of kilobytes; the read itself has no limit yet
        let text = "x".repeat(256 << 10);
        let line = format!("{{\"op\":\"note\",\"text\":\"{text}\"}}\n");
        assert_eq!(read(line.as_bytes()), Ok(Req::Note { text }));
    }

    #[test]
    fn replies() {
        assert_eq!(parse_reply("{\"ok\":true}\n").unwrap()["ok"], true);
        assert_eq!(parse_reply("{\"paused\":false,\"onDesktop\":true}").unwrap()["onDesktop"], true);
        assert_eq!(parse_reply("{\"error\":\"Deep Field is busy; try again\"}\n"), Err("Deep Field is busy; try again".into()));
        // an error that isn't text is not taken for one
        assert!(parse_reply("{\"error\":3}").is_ok());
        for bad in ["", "\n", "ok", "{"] {
            assert_eq!(parse_reply(bad), Err("Deep Field gave an answer this command doesn't understand".into()), "{bad:?}");
        }
    }
}
