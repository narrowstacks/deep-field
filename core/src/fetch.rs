//! The seam the core's download stores (`cloud_history::store`, `live_earth_feeds::FeedStore`)
//! reach the network and the time through: each app hands them its HTTP client as a `Fetch`, and
//! the real `SystemClock` (tests use a fake one).

/// How a store reaches the network: one GET. Called from worker threads (or the caller's thread
/// while a store waits), so it may block.
pub trait Fetch: Send + Sync {
    /// The body of `url`, when the server answers 2xx within `timeout` seconds and sends at most
    /// `max_bytes` (refusing a longer one as soon as it knows, with `FetchError::TooLarge`).
    fn get(&self, url: &str, max_bytes: usize, timeout: f64) -> Result<Vec<u8>, FetchError>;
}

/// Why a fetch gave nothing.
#[derive(Debug)]
pub enum FetchError {
    /// Longer than allowed: final, since asking again gets the same answer.
    TooLarge(usize),
    Failed(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::TooLarge(n) => write!(f, "the answer is longer than {n} bytes"),
            FetchError::Failed(why) => f.write_str(why),
        }
    }
}

/// The time, in Unix seconds, and a way to wait. Retries and the back-off after a failure are
/// timed by it.
pub trait Clock: Send + Sync {
    fn now(&self) -> f64;
    fn sleep(&self, seconds: f64);
}

/// The real clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> f64 {
        unix(std::time::SystemTime::now())
    }
    fn sleep(&self, seconds: f64) {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    }
}

/// A file time as Unix seconds (negative before 1970).
pub fn unix(t: std::time::SystemTime) -> f64 {
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(e) => -e.duration().as_secs_f64(),
    }
}
