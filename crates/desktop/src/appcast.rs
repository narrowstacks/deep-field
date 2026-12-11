//! Which update feed an installed copy reads. Pure choice logic (no registry, no environment), so
//! it is tested on every platform; the Windows host reads the two values and calls `choose`.

/// Where an appcast URL came from, for the log line.
#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    Env,
    Registry,
    Default,
}

/// One override that was set but unusable, so the caller can log why it was skipped.
#[derive(Debug, PartialEq, Eq)]
pub struct Rejected {
    pub source: Source,
    pub value: String,
}

fn is_http_url(s: &str) -> bool {
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    // a host is required, and no control characters or spaces, which also keeps the string safe
    // to hand to WinSparkle as one NUL-terminated line
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/') && !s.chars().any(|c| c.is_control() || c.is_whitespace()))
}

/// The feed to use: the environment variable's value if it is an http(s) URL, else the registry
/// value's, else `default`. A value that is set but not a URL is skipped and returned in the
/// second element, so the caller can log it; an empty or unset value is not an override at all.
/// The environment wins since a terminal's variable is the more deliberate and temporary of the
/// two. The EdDSA check is WinSparkle's and applies to whichever feed is chosen.
pub fn choose(env: Option<&str>, registry: Option<&str>, default: &str) -> (String, Source, Vec<Rejected>) {
    let mut rejected = Vec::new();
    for (value, source) in [(env, Source::Env), (registry, Source::Registry)] {
        let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else { continue };
        if is_http_url(v) {
            return (v.to_string(), source, rejected);
        }
        rejected.push(Rejected { source, value: v.to_string() });
    }
    (default.to_string(), Source::Default, rejected)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: &str = "https://example.com/appcast.xml";

    #[test]
    fn no_override_gives_the_default() {
        assert_eq!(choose(None, None, DEFAULT), (DEFAULT.into(), Source::Default, vec![]));
        assert_eq!(choose(Some(""), Some("  "), DEFAULT), (DEFAULT.into(), Source::Default, vec![]));
    }

    #[test]
    fn the_environment_beats_the_registry() {
        let (url, source, _) = choose(Some("http://localhost:8000/a.xml"), Some("https://r.test/a.xml"), DEFAULT);
        assert_eq!((url.as_str(), source), ("http://localhost:8000/a.xml", Source::Env));
    }

    #[test]
    fn the_registry_is_used_alone() {
        let (url, source, _) = choose(None, Some(" https://r.test/a.xml "), DEFAULT);
        assert_eq!((url.as_str(), source), ("https://r.test/a.xml", Source::Registry));
    }

    #[test]
    fn a_bad_value_is_skipped_and_reported() {
        let (url, source, rejected) = choose(Some("ftp://x/a.xml"), Some("https://r.test/a.xml"), DEFAULT);
        assert_eq!((url.as_str(), source), ("https://r.test/a.xml", Source::Registry));
        assert_eq!(rejected, vec![Rejected { source: Source::Env, value: "ftp://x/a.xml".into() }]);
        let (url, source, rejected) = choose(Some("nonsense"), None, DEFAULT);
        assert_eq!((url.as_str(), source), (DEFAULT, Source::Default));
        assert_eq!(rejected.len(), 1);
    }

    #[test]
    fn only_http_urls_with_a_host_pass() {
        for bad in ["https://", "http:///a", "file:///c:/a.xml", "https://a b/c", "javascript:alert(1)", "https://x/\u{1}"] {
            assert_eq!(choose(Some(bad), None, DEFAULT).1, Source::Default, "{bad}");
        }
    }
}
