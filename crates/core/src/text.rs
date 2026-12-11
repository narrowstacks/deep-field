//! The words the apps show, looked up by id in the Fluent files under `crates/core/locales/`
//! (one folder per language, `en` the source every other one falls back to). The files are built
//! into the core, so the Windows and Linux apps carry them and the Mac reads them through the C
//! interface with the rest of the catalog. `docs/LOCALIZATION.md` covers the ids and how to add
//! a language.
//!
//! `text` answers a message without arguments as a `&'static str`, so the many `title()`
//! functions keep their signatures: each answer is kept for the life of the process (a few
//! hundred short strings per language, so the memory this holds is bounded). `format` fills in a
//! message's arguments and returns a new `String` each time.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

/// Every language the apps ship, by tag, with its files. English must stay first: it is the
/// fallback for a message a translation doesn't have yet.
static LOCALES: &[(&str, &[(&str, &str)])] = &[(
    "en",
    &[
        ("options.ftl", include_str!("../locales/en/options.ftl")),
        ("scenes.ftl", include_str!("../locales/en/scenes.ftl")),
        ("sliders.ftl", include_str!("../locales/en/sliders.ftl")),
        ("schedule.ftl", include_str!("../locales/en/schedule.ftl")),
        ("controls.ftl", include_str!("../locales/en/controls.ftl")),
        ("desktop.ftl", include_str!("../locales/en/desktop.ftl")),
        ("customize.ftl", include_str!("../locales/en/customize.ftl")),
        ("colors.ftl", include_str!("../locales/en/colors.ftl")),
        ("notes.ftl", include_str!("../locales/en/notes.ftl")),
        ("mac.ftl", include_str!("../locales/en/mac.ftl")),
        ("hosts.ftl", include_str!("../locales/en/hosts.ftl")),
    ],
)];

/// The languages to look in, most wanted first, always ending in English.
struct Chain {
    bundles: Vec<FluentBundle<FluentResource>>,
    /// `text`'s answers so far, by id.
    kept: HashMap<String, &'static str>,
}

fn bundle(tag: &str, files: &[(&str, &str)]) -> FluentBundle<FluentResource> {
    let lang: LanguageIdentifier = tag.parse().unwrap_or_default();
    let mut b = FluentBundle::new_concurrent(vec![lang]);
    // Fluent wraps each filled-in value in Unicode isolation marks for right-to-left text by
    // default; none of the languages here need them, and they'd show in the apps' plain labels
    b.set_use_isolating(false);
    for (name, source) in files {
        let resource = FluentResource::try_new(source.to_string()).unwrap_or_else(|(r, errors)| {
            crate::log_error!("{tag}/{name} has {} Fluent syntax errors; the rest of it still reads", errors.len());
            r
        });
        if let Err(errors) = b.add_resource(resource) {
            crate::log_error!("{tag}/{name} repeats {} message ids; the first of each is used", errors.len());
        }
    }
    b
}

/// The tags `preferred` asks for that the apps have, best first: an exact match, then the
/// language alone ("pt-BR" finds "pt"), then English.
fn negotiate(preferred: &[&str]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for want in preferred {
        let want = want.replace('_', "-");
        let lang = want.split('-').next().unwrap_or("");
        let hit = LOCALES.iter().find(|(tag, _)| tag.eq_ignore_ascii_case(&want))
            .or_else(|| LOCALES.iter().find(|(tag, _)| tag.eq_ignore_ascii_case(lang)));
        if let Some((tag, _)) = hit {
            if !out.contains(tag) {
                out.push(tag);
            }
        }
    }
    if !out.contains(&"en") {
        out.push("en");
    }
    out
}

fn chain_for(preferred: &[&str]) -> Chain {
    let bundles = negotiate(preferred)
        .into_iter()
        .map(|tag| {
            let (_, files) = LOCALES.iter().find(|(t, _)| *t == tag).expect("negotiate names a shipped locale");
            bundle(tag, files)
        })
        .collect();
    Chain { bundles, kept: HashMap::new() }
}

fn state() -> &'static RwLock<Chain> {
    static STATE: OnceLock<RwLock<Chain>> = OnceLock::new();
    STATE.get_or_init(|| RwLock::new(chain_for(&[])))
}

/// Picks the language the words come in from the person's preferred languages (BCP 47 tags,
/// most wanted first, as the OS lists them). Until an app calls this, everything is English.
/// Answers `text` gave before stay valid; later calls answer in the new language.
pub fn set_languages(preferred: &[&str]) {
    let chain = chain_for(preferred);
    *state().write().unwrap_or_else(|e| e.into_inner()) = chain;
}

/// The language tags in use, best first, ending in English.
pub fn languages() -> Vec<String> {
    let s = state().read().unwrap_or_else(|e| e.into_inner());
    s.bundles.iter().map(|b| b.locales[0].to_string()).collect()
}

/// Splits `id` into a message and, after a dot, one of its attributes (`slider-bloom.help`).
fn split(id: &str) -> (&str, Option<&str>) {
    match id.split_once('.') {
        Some((m, a)) => (m, Some(a)),
        None => (id, None),
    }
}

/// The message or attribute `id` in the first language that has it, filled in with `args`.
fn lookup(chain: &Chain, id: &str, args: Option<&FluentArgs>) -> Option<String> {
    let (message, attribute) = split(id);
    chain.bundles.iter().find_map(|b| {
        let m = b.get_message(message)?;
        let pattern = match attribute {
            Some(a) => m.get_attribute(a)?.value(),
            None => m.value()?,
        };
        let mut errors = Vec::new();
        let out = b.format_pattern(pattern, args, &mut errors).into_owned();
        if !errors.is_empty() {
            crate::log_warn!("text {id}: {errors:?}");
        }
        Some(out)
    })
}

#[cfg(test)]
fn used_ids() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static USED: OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    USED.get_or_init(Default::default)
}

/// Notes that a message was asked for, so a test can find English messages nothing uses.
#[cfg(test)]
fn record(id: &str) {
    used_ids().lock().unwrap().insert(id.to_string());
}

/// Every message asked for so far in this test run.
#[cfg(test)]
pub(crate) fn used() -> std::collections::HashSet<String> {
    used_ids().lock().unwrap().clone()
}

/// What `id` is missing as: in a test, a failure, so a typo can't ship; in the apps, the id
/// itself, which reads oddly but shows where the gap is.
fn missing(id: &str) -> String {
    if cfg!(test) {
        panic!("no message {id} in crates/core/locales/en");
    }
    crate::log_warn!("no message {id}");
    id.to_string()
}

/// The message (or `message.attribute`) `id`, which takes no arguments.
pub fn text(id: &str) -> &'static str {
    #[cfg(test)]
    record(id);
    if let Some(&kept) = state().read().unwrap_or_else(|e| e.into_inner()).kept.get(id) {
        return kept;
    }
    let mut s = state().write().unwrap_or_else(|e| e.into_inner());
    if let Some(&kept) = s.kept.get(id) {
        return kept;
    }
    let found = lookup(&s, id, None).unwrap_or_else(|| missing(id));
    let kept: &'static str = Box::leak(found.into_boxed_str());
    s.kept.insert(id.to_string(), kept);
    kept
}

/// Whether the message or attribute `id` exists, for optional text such as a slider's help.
pub fn has(id: &str) -> bool {
    let s = state().read().unwrap_or_else(|e| e.into_inner());
    let (message, attribute) = split(id);
    s.bundles.iter().any(|b| {
        b.get_message(message).is_some_and(|m| match attribute {
            Some(a) => m.get_attribute(a).is_some(),
            None => m.value().is_some(),
        })
    })
}

/// The attribute names of message `id` (`help`, `wormhole`), in the first language that has it.
pub fn attributes(id: &str) -> Vec<String> {
    let s = state().read().unwrap_or_else(|e| e.into_inner());
    s.bundles.iter().find_map(|b| b.get_message(id)).map_or_else(Vec::new, |m| m.attributes().map(|a| a.id().to_string()).collect())
}

/// `text(id)` if it exists, else None.
pub fn optional(id: &str) -> Option<&'static str> {
    has(id).then(|| text(id))
}

/// An argument for `format`: a string, already written as it should read, or a number, which
/// Fluent can also use to pick a plural form.
pub enum Arg<'a> {
    Str(&'a str),
    Num(f64),
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(s: &'a str) -> Self {
        Arg::Str(s)
    }
}
impl<'a> From<&'a String> for Arg<'a> {
    fn from(s: &'a String) -> Self {
        Arg::Str(s)
    }
}
impl From<f64> for Arg<'_> {
    fn from(x: f64) -> Self {
        Arg::Num(x)
    }
}
impl From<i64> for Arg<'_> {
    fn from(x: i64) -> Self {
        Arg::Num(x as f64)
    }
}

/// The message `id` with its arguments filled in by name.
pub fn format(id: &str, args: &[(&str, Arg)]) -> String {
    #[cfg(test)]
    record(id);
    let mut fa = FluentArgs::new();
    for (name, value) in args {
        match value {
            Arg::Str(s) => fa.set(*name, FluentValue::from(s.to_string())),
            Arg::Num(x) => fa.set(*name, FluentValue::from(*x)),
        }
    }
    let s = state().read().unwrap_or_else(|e| e.into_inner());
    lookup(&s, id, Some(&fa)).unwrap_or_else(|| missing(id))
}

/// Formats the message `id` with named arguments: `tr!("value-km", value = km)`.
#[macro_export]
macro_rules! tr {
    ($id:expr) => { $crate::text::text($id) };
    ($id:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::text::format($id, &[$((stringify!($name), $crate::text::Arg::from($value))),+])
    };
}

/// The English files whose messages other crates ask for, each with the source folders that ask:
/// every id in them must be written out whole, as a string literal, somewhere in those folders
/// (`text("tray-quit")`, never `format!("tray-{}")`), so a test can find a message nothing asks
/// for. The core's own files are checked as they're asked for instead
/// (`catalog::tests::every_message_is_used`), since the core builds their ids from saved names.
#[cfg(test)]
pub(crate) const ASKED_IN_SOURCE: &[(&str, &[&str])] = &[
    ("desktop.ftl", &["crates/desktop/src", "crates/windows/src", "crates/linux/src"]),
    ("customize.ftl", &["crates/customize/src"]),
    ("notes.ftl", &["crates/core/src", "crates/windows/src", "crates/linux/src"]),
    ("mac.ftl", &["Sources"]),
    ("hosts.ftl", &["crates/windows/src", "crates/linux/src"]),
];

/// Every message id (and `message.attribute`) in a language's files (or only the file `only`),
/// for the tests.
#[cfg(test)]
pub(crate) fn ids_in(tag: &str, only: Option<&str>) -> Vec<String> {
    use fluent_syntax::ast::Entry;
    let (_, files) = LOCALES.iter().find(|(t, _)| *t == tag).unwrap();
    let mut out = Vec::new();
    for (name, source) in files.iter().filter(|(name, _)| only.is_none_or(|o| o == *name)) {
        let r = FluentResource::try_new(source.to_string()).unwrap_or_else(|(_, e)| panic!("{tag}/{name}: {e:?}"));
        for entry in r.entries() {
            if let Entry::Message(m) = entry {
                if m.value.is_some() {
                    out.push(m.id.name.to_string());
                }
                out.extend(m.attributes.iter().map(|a| format!("{}.{}", m.id.name, a.id.name)));
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) fn ids(tag: &str) -> Vec<String> {
    ids_in(tag, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_parses_and_no_id_repeats() {
        for (tag, files) in LOCALES {
            let mut seen = std::collections::HashSet::new();
            let mut b = FluentBundle::new_concurrent(vec![tag.parse::<LanguageIdentifier>().unwrap()]);
            for (name, source) in *files {
                let r = FluentResource::try_new(source.to_string()).unwrap_or_else(|(_, e)| panic!("{tag}/{name}: {e:?}"));
                b.add_resource(r).unwrap_or_else(|e| panic!("{tag}/{name}: {e:?}"));
            }
            for id in ids(tag) {
                assert!(seen.insert(id.clone()), "{tag}: {id} twice");
            }
        }
    }

    /// The English follows the rules of ASD-STE100 Simplified Technical English that a test can
    /// check (docs/writing-ui-text.md): no contractions or semicolons, and no sentence over 25
    /// words, with text in parentheses as one word. Word choice and voice still need a reader.
    #[test]
    fn english_follows_simplified_technical_english() {
        const CONTRACTIONS: [&str; 7] = ["n't", "'re", "'ll", "'ve", "'d ", "it's", "that's"];
        let mut problems = Vec::new();
        for (name, source) in LOCALES[0].1 {
            for (n, line) in source.lines().enumerate() {
                let line = line.trim_start();
                if line.starts_with('#') {
                    continue;
                }
                let Some((_, value)) = line.split_once(" = ") else { continue };
                let at = format!("en/{name}:{}", n + 1);
                let lower = format!("{} ", value.to_lowercase().replace(['\u{2019}'], "'"));
                if let Some(c) = CONTRACTIONS.iter().find(|c| lower.contains(*c)) {
                    problems.push(format!("{at}: contraction ({}): {value}", c.trim()));
                }
                if value.contains(';') {
                    problems.push(format!("{at}: semicolon: {value}"));
                }
                // Text in parentheses counts as one word, as the standard counts it.
                let mut flat = String::new();
                let mut depth = 0;
                for ch in value.chars() {
                    match ch {
                        '(' => { depth += 1; if depth == 1 { flat.push_str(" x ") } }
                        ')' => depth -= 1,
                        _ if depth == 0 => flat.push(ch),
                        _ => {}
                    }
                }
                for sentence in flat.split(['.', '?', '!', ':']) {
                    let words = sentence.split_whitespace().count();
                    if words > 25 {
                        problems.push(format!("{at}: {words} words in one sentence: {}", sentence.trim()));
                    }
                }
            }
        }
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }

    /// A translation may leave messages out (English fills them in) but may not add ones English
    /// doesn't have, which would be a typo or a message English has since dropped.
    #[test]
    fn translations_only_have_english_ids() {
        let english: std::collections::HashSet<String> = ids("en").into_iter().collect();
        for (tag, _) in &LOCALES[1..] {
            for id in ids(tag) {
                assert!(english.contains(&id), "{tag} has {id}, which English doesn't");
            }
        }
    }

    /// Each message in a file other crates read is named in their source (`ASKED_IN_SOURCE`).
    #[test]
    fn messages_other_crates_read_are_asked_for() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fn read_all(dir: &std::path::Path, out: &mut String) {
            for e in std::fs::read_dir(dir).unwrap_or_else(|_| panic!("no {}", dir.display())) {
                let p = e.unwrap().path();
                if p.is_dir() {
                    read_all(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs" || x == "swift") {
                    out.push_str(&std::fs::read_to_string(&p).unwrap());
                }
            }
        }
        for (file, dirs) in ASKED_IN_SOURCE {
            let mut source = String::new();
            for dir in *dirs {
                read_all(&root.join(dir), &mut source);
            }
            let unused: Vec<String> = ids_in("en", Some(file)).into_iter().filter(|id| !source.contains(&format!("\"{id}\""))).collect();
            assert!(unused.is_empty(), "{file}: messages nothing in {dirs:?} asks for: {unused:?}");
            // and the other way: each literal id those folders hand to text or tr! exists
            let english = ids("en");
            // a bare tr is the Swift's lookup (DeepFieldKit/Core/Words.swift)
            for marker in ["text(\"", "tr!(\"", "tr(\""] {
                for (i, _) in source.match_indices(marker) {
                    // text( alone, not a function whose name ends in it
                    if source[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
                        continue;
                    }
                    let rest = &source[i + marker.len()..];
                    let id = &rest[..rest.find('"').unwrap()];
                    assert!(english.iter().any(|e| e == id), "{dirs:?} ask for {id}, which isn't in locales/en");
                }
            }
        }
    }

    #[test]
    fn negotiation_falls_back_to_the_language_then_english() {
        assert_eq!(negotiate(&[]), ["en"]);
        assert_eq!(negotiate(&["en-GB"]), ["en"]);
        assert_eq!(negotiate(&["xx-YY", "en_US"]), ["en"]);
    }

    #[test]
    fn filled_in_text_has_no_isolation_marks() {
        let s = tr!("value-km", value = "12");
        assert_eq!(s, "12 km");
        assert!(!s.contains('\u{2068}'));
    }
}
