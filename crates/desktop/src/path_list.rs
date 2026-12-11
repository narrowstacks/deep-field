//! Editing a `;`-separated PATH string, for `deepfield install` and `uninstall`. Pure string work
//! (no registry), so it is tested on every platform.

/// An entry as compared: surrounding spaces and quotes, a trailing slash and case don't matter.
/// `%VAR%` text is compared as written, never expanded.
fn norm(entry: &str) -> String {
    let e = entry.trim();
    let e = e.strip_prefix('"').unwrap_or(e);
    let e = e.strip_suffix('"').unwrap_or(e);
    e.trim().trim_end_matches(['\\', '/']).to_lowercase()
}

fn same_dir(entry: &str, dir: &str) -> bool {
    let (e, d) = (norm(entry), norm(dir));
    !e.is_empty() && e == d
}

/// True when `dir` is one of the entries.
pub fn contains(raw: &str, dir: &str) -> bool {
    raw.split(';').any(|p| same_dir(p, dir))
}

/// The PATH string with `dir` added (`on`) or taken off, or `None` when it is already as asked.
/// Every other entry is kept byte for byte, in order, and a trailing `;` stays, so taking ours
/// off again gives back the original. Adding never duplicates an entry that differs only in case,
/// a trailing slash or quotes; removing takes off every such duplicate.
pub fn edit(raw: &str, dir: &str, on: bool) -> Option<String> {
    let had = contains(raw, dir);
    if had == on {
        return None;
    }
    if on {
        let dir = dir.trim();
        return Some(if raw.trim().is_empty() {
            dir.to_string()
        } else if raw.ends_with(';') {
            format!("{raw}{dir};")
        } else {
            format!("{raw};{dir}")
        });
    }
    Some(raw.split(';').filter(|p| !same_dir(p, dir)).collect::<Vec<_>>().join(";"))
}

/// The longest an environment variable can be, in UTF-16 characters: past it, Windows leaves the
/// variable out of new programs' environments, so no command on the PATH is found.
pub const PATH_MAX: usize = 32_767;
/// Past this the Environment Variables window can't edit the value, and older tools (`setx`
/// among them) cut it short when they write it back.
pub const PATH_EDITABLE: usize = 2_047;

/// What adding to the user's PATH would do, by the new value's length.
#[derive(Debug, PartialEq, Eq)]
pub enum PathLength {
    Fine,
    /// Long enough for the note to say so, with its length.
    Long(usize),
    /// Too long to work; nothing should be written.
    TooLong(usize),
}

pub fn path_length(new: &str) -> PathLength {
    let n = new.encode_utf16().count();
    if n > PATH_MAX {
        PathLength::TooLong(n)
    } else if n > PATH_EDITABLE {
        PathLength::Long(n)
    } else {
        PathLength::Fine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_near_the_limits_is_flagged() {
        assert_eq!(path_length(D), PathLength::Fine);
        assert_eq!(path_length(&"a".repeat(PATH_EDITABLE)), PathLength::Fine);
        assert_eq!(path_length(&"a".repeat(PATH_EDITABLE + 1)), PathLength::Long(PATH_EDITABLE + 1));
        assert_eq!(path_length(&"a".repeat(PATH_MAX + 1)), PathLength::TooLong(PATH_MAX + 1));
        // counted in UTF-16 units, as Windows counts them
        assert_eq!(path_length(&"\u{1F30C}".repeat(1024)), PathLength::Long(2048));
    }

    const D: &str = r"C:\Users\me\AppData\Local\Deep Field";

    #[test]
    fn adds_to_the_end() {
        assert_eq!(edit(r"C:\a;C:\b", D, true).as_deref(), Some(format!(r"C:\a;C:\b;{D}").as_str()));
    }

    #[test]
    fn adds_to_an_empty_path() {
        assert_eq!(edit("", D, true).as_deref(), Some(D));
        assert_eq!(edit("  ", D, true).as_deref(), Some(D));
        assert_eq!(edit(";", D, true).as_deref(), Some(format!(";{D};").as_str()));
    }

    #[test]
    fn keeps_a_trailing_semicolon() {
        let with = edit(r"C:\a;", D, true).unwrap();
        assert_eq!(with, format!(r"C:\a;{D};"));
        assert_eq!(edit(&with, D, false).as_deref(), Some(r"C:\a;"));
    }

    #[test]
    fn add_then_remove_round_trips() {
        for raw in [r"C:\a", r"C:\a;C:\b", r"C:\a;;C:\b;", r"%USERPROFILE%\bin;C:\a"] {
            let with = edit(raw, D, true).unwrap();
            assert_eq!(edit(&with, D, false).as_deref(), Some(raw));
        }
    }

    #[test]
    fn does_not_duplicate() {
        assert_eq!(edit(&format!(r"C:\a;{D}"), D, true), None);
        assert_eq!(edit(&format!(r"C:\a;{}\", D.to_uppercase()), D, true), None);
        assert_eq!(edit(&format!(r#"C:\a;"{D}""#), D, true), None);
        assert_eq!(edit(&format!(r"C:\a; {D}/ "), D, true), None);
    }

    #[test]
    fn remove_takes_off_every_duplicate_and_leaves_the_rest() {
        let low = D.to_lowercase();
        let raw = format!(r"%USERPROFILE%\bin;{D};C:\Program Files\x\;{low}\;;");
        assert_eq!(edit(&raw, D, false).as_deref(), Some(r"%USERPROFILE%\bin;C:\Program Files\x\;;"));
    }

    #[test]
    fn remove_when_absent_is_a_no_op() {
        assert_eq!(edit(r"C:\a;C:\b", D, false), None);
        assert_eq!(edit("", D, false), None);
    }

    #[test]
    fn removing_the_only_entry_leaves_an_empty_path() {
        assert_eq!(edit(D, D, false).as_deref(), Some(""));
    }

    #[test]
    fn variable_entries_are_kept_as_written_and_never_expanded() {
        let raw = r"%USERPROFILE%\bin;%SystemRoot%\system32";
        let with = edit(raw, D, true).unwrap();
        assert!(with.starts_with(raw));
        // a literal %VAR% entry does not count as the folder it might expand to
        assert!(!contains(r"%LOCALAPPDATA%\Deep Field", D));
        // and an entry for %VAR% itself is matched as text
        assert!(contains(r"%LOCALAPPDATA%\Deep Field\", r"%localappdata%\Deep Field"));
    }

    #[test]
    fn other_quoted_entries_survive() {
        let raw = r#""C:\Program Files\x";C:\a"#;
        assert_eq!(edit(raw, D, true).as_deref(), Some(format!("{raw};{D}").as_str()));
    }

    #[test]
    fn empty_entries_never_match() {
        assert!(!contains(";;", ""));
        assert_eq!(edit(";;", "", false), None);
    }
}
