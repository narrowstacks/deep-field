//! Telling the user a newer version is out, for a copy that can't update itself (the Linux
//! archive): when a check is due, what the feed says the newest release is, whether that is newer
//! than this copy, and what to show. The host fetches the feed and shows the result; this half
//! has no I/O, so it's tested on every platform.
//!
//! The feed is the Mac's Sparkle appcast, which every release already publishes as an asset: no
//! API rate limit or token, and `releases/latest` skips prereleases, so it names the newest stable
//! release. Every platform ships from the same tag and VERSION, so the Mac's version is everyone's.

/// The newest stable release's appcast (`scripts/release/appcast.sh`).
pub const APPCAST_URL: &str = "https://github.com/narrowstacks/deep-field/releases/latest/download/appcast.xml";
/// The releases, each at `tag/v<version>`.
pub const RELEASES_URL: &str = "https://github.com/narrowstacks/deep-field/releases";
/// How often the automatic check runs, in seconds: once a day, as Sparkle does by default.
pub const CHECK_INTERVAL: u64 = 24 * 60 * 60;
/// The appcast is a few kilobytes; anything far bigger isn't it.
pub const MAX_FEED_BYTES: usize = 256 * 1024;
/// The fetch's timeout, in seconds.
pub const TIMEOUT_SECS: u64 = 20;

/// The tray checkbox that turns the daily check on or off.
pub const AUTO_TITLE: &str = "Check for Updates Automatically";

/// Whether the automatic check is due at `now` (Unix seconds), last run at `last`. One never run
/// is due, and so is one dated after `now`, since the clock was set back past it.
pub fn due(last: Option<u64>, now: u64) -> bool {
    match last {
        None => true,
        Some(last) => last > now || now - last >= CHECK_INTERVAL,
    }
}

/// The version the appcast's first item names (its `sparkle:shortVersionString`), trimmed.
pub fn feed_version(appcast: &str) -> Option<String> {
    const OPEN: &str = "<sparkle:shortVersionString>";
    let start = appcast.find(OPEN)? + OPEN.len();
    let len = appcast[start..].find('<')?;
    let v = appcast[start..start + len].trim();
    Version::parse(v).map(|_| v.to_string())
}

/// A version as VERSION writes it: numbers split by dots, and an optional prerelease after a `-`
/// (`1.2.0-beta.1`), which orders before the release itself as in Semantic Versioning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    numbers: Vec<u64>,
    pre: Vec<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches('v');
        // build metadata doesn't order
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (s, None),
        };
        let numbers = core.split('.').map(|n| n.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?;
        let pre: Vec<String> = pre.map(|p| p.split('.').map(str::to_string).collect()).unwrap_or_default();
        if pre.iter().any(String::is_empty) {
            return None;
        }
        Some(Version { numbers, pre })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Version) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        // missing numbers count as 0, so 1.2 is 1.2.0
        let n = self.numbers.len().max(other.numbers.len());
        for i in 0..n {
            let (a, b) = (self.numbers.get(i).unwrap_or(&0), other.numbers.get(i).unwrap_or(&0));
            match a.cmp(b) {
                Ordering::Equal => {}
                o => return o,
            }
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            _ => {}
        }
        for (a, b) in self.pre.iter().zip(&other.pre) {
            // numeric identifiers order as numbers and before words
            let o = match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                (Ok(_), Err(_)) => Ordering::Less,
                (Err(_), Ok(_)) => Ordering::Greater,
                _ => a.cmp(b),
            };
            if o != Ordering::Equal {
                return o;
            }
        }
        self.pre.len().cmp(&other.pre.len())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Whether `latest` should be offered to a copy at `current`: a stable release newer than it.
/// False when either doesn't read as a version (a development build's "dev" never asks).
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (Version::parse(latest), Version::parse(current)) {
        (Some(l), Some(c)) => !l.is_prerelease() && l > c,
        _ => false,
    }
}

/// The release page of `version`, where its archives are.
pub fn release_page(version: &str) -> String {
    format!("{RELEASES_URL}/tag/v{version}")
}

/// The tray item that opens the newer release's page.
pub fn available_title(version: &str) -> String {
    format!("Version {version} is available...")
}

/// What one check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// The feed's newest version, which may or may not be newer than this copy.
    Latest(String),
    /// The feed couldn't be fetched or read; the reason, for the log.
    Failed(String),
}

/// What a check leads to: the version to offer in the tray (if any), whether to show a
/// notification, and the state to keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The newer version the tray offers, if there is one.
    pub available: Option<String>,
    /// A notification's summary and body, if one is due.
    pub notify: Option<(String, String)>,
    /// The newest version the feed named, to keep; the last one kept when the check failed.
    pub latest: Option<String>,
}

/// Works out what a check that `found` this means for a copy at `current`, given the newest
/// version an earlier check saw (`seen`). An automatic check notifies only about a version it
/// hasn't reported before, so a daily check doesn't repeat itself; one from the tray (`manual`)
/// always answers, also when this copy is the newest or the check failed. A failed automatic
/// check says nothing, as when offline.
pub fn outcome(found: &Found, current: &str, seen: Option<&str>, manual: bool) -> Outcome {
    match found {
        Found::Latest(latest) => {
            let newer = is_newer(latest, current);
            let notify = if newer && (manual || seen != Some(latest.as_str())) {
                Some((format!("Deep Field {latest} is available"),
                      format!("You have {current}. Download the new version from its release page, or from the tray \
                               menu's \"{}\" item.", available_title(latest))))
            } else if manual && !newer {
                Some(("Deep Field is up to date".to_string(), format!("{current} is the newest version.")))
            } else {
                None
            };
            Outcome { available: newer.then(|| latest.clone()), notify, latest: Some(latest.clone()) }
        }
        Found::Failed(_) => {
            let available = seen.filter(|s| is_newer(s, current)).map(str::to_string);
            let notify = manual.then(|| {
                ("Couldn't check for updates".to_string(),
                 "Deep Field couldn't reach GitHub. Check the connection and try again.".to_string())
            });
            Outcome { available, notify, latest: seen.map(str::to_string) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_due_daily_and_after_the_clock_goes_back() {
        assert!(due(None, 1000));
        assert!(!due(Some(1000), 1000 + CHECK_INTERVAL - 1));
        assert!(due(Some(1000), 1000 + CHECK_INTERVAL));
        assert!(due(Some(5000), 1000));
    }

    #[test]
    fn versions_order_as_semver() {
        assert!(is_newer("0.4.11", "0.4.10"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.4.10", "0.4.10"));
        assert!(!is_newer("0.4.9", "0.4.10"));
        // 1.2 is 1.2.0
        assert!(!is_newer("1.2", "1.2.0"));
        assert!(is_newer("1.2.1", "1.2"));
        // a release is newer than its own prerelease
        assert!(is_newer("1.0.0", "1.0.0-beta.2"));
        assert!(is_newer("v1.0.0", "1.0.0-rc.1"));
        let v = |s| Version::parse(s).unwrap();
        assert!(v("1.0.0-alpha") < v("1.0.0-alpha.1"));
        assert!(v("1.0.0-alpha.1") < v("1.0.0-alpha.beta"));
        assert!(v("1.0.0-beta.2") < v("1.0.0-beta.11"));
        assert!(v("1.0.0-rc.1") < v("1.0.0"));
        assert_eq!(v("1.0.0+build.5"), v("1.0.0"));
    }

    #[test]
    fn prereleases_and_unreadable_versions_are_never_offered() {
        assert!(!is_newer("2.0.0-beta.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "dev"));
        assert!(!is_newer("soon", "1.0.0"));
        assert!(Version::parse("1..2").is_none());
        assert!(Version::parse("1.0.0-").is_none());
    }

    #[test]
    fn the_feed_names_its_version() {
        let feed = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Deep Field</title>
    <item>
      <title>Deep Field 0.5.0</title>
      <sparkle:version>812</sparkle:version>
      <sparkle:shortVersionString>0.5.0</sparkle:shortVersionString>
      <enclosure url="https://example.invalid/DeepField.dmg" type="application/octet-stream" />
    </item>
  </channel>
</rss>"#;
        assert_eq!(feed_version(feed).as_deref(), Some("0.5.0"));
        assert_eq!(feed_version("<html>Not Found</html>"), None);
        assert_eq!(feed_version("<sparkle:shortVersionString>soon</sparkle:shortVersionString>"), None);
    }

    #[test]
    fn a_new_version_is_reported_once_automatically_and_every_time_by_hand() {
        let found = Found::Latest("0.5.0".into());
        let first = outcome(&found, "0.4.10", Some("0.4.10"), false);
        assert_eq!(first.available.as_deref(), Some("0.5.0"));
        assert!(first.notify.as_ref().unwrap().0.contains("0.5.0"));
        assert_eq!(first.latest.as_deref(), Some("0.5.0"));
        // the next day's check keeps the tray item but says nothing new
        let again = outcome(&found, "0.4.10", first.latest.as_deref(), false);
        assert_eq!(again.available.as_deref(), Some("0.5.0"));
        assert_eq!(again.notify, None);
        // asked from the tray, it answers
        assert!(outcome(&found, "0.4.10", Some("0.5.0"), true).notify.is_some());
    }

    #[test]
    fn up_to_date_and_failures_speak_only_when_asked() {
        let same = Found::Latest("0.4.10".into());
        assert_eq!(outcome(&same, "0.4.10", None, false), Outcome { available: None, notify: None, latest: Some("0.4.10".into()) });
        assert_eq!(outcome(&same, "0.4.10", None, true).notify.unwrap().0, "Deep Field is up to date");
        let failed = Found::Failed("offline".into());
        let quiet = outcome(&failed, "0.4.10", Some("0.5.0"), false);
        // offline, the version an earlier check found is still offered
        assert_eq!(quiet, Outcome { available: Some("0.5.0".into()), notify: None, latest: Some("0.5.0".into()) });
        assert!(outcome(&failed, "0.4.10", None, true).notify.is_some());
        // after updating, the version seen before isn't offered any more
        assert_eq!(outcome(&failed, "0.5.0", Some("0.5.0"), false).available, None);
    }

    #[test]
    fn the_release_page_is_the_versions_tag() {
        assert_eq!(release_page("0.5.0"), "https://github.com/narrowstacks/deep-field/releases/tag/v0.5.0");
        assert_eq!(available_title("0.5.0"), "Version 0.5.0 is available...");
    }
}
