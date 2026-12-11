//! One command's options: `--name value` (or `--name=value`) for those that take a value, bare
//! flags, and everything else positional.

use std::collections::{HashMap, HashSet};

use crate::keys::read_number;

/// An option given more than once keeps its last value in `options`, and every value in order in
/// `all`. Everything after `--` is positional.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ParsedArgs {
    pub positional: Vec<String>,
    pub options: HashMap<String, String>,
    pub all: HashMap<String, Vec<String>>,
    pub flags: HashSet<String>,
}

impl ParsedArgs {
    pub fn new(args: &[String], values: &[&str], flags: &[&str]) -> Result<ParsedArgs, String> {
        let mut p = ParsedArgs::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if a == "--" {
                p.positional.extend(args[i + 1..].iter().cloned());
                break;
            }
            if a.starts_with("--") {
                let (name, inline) = match a.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (a.clone(), None),
                };
                if values.contains(&name.as_str()) {
                    let value = match inline {
                        Some(v) => v,
                        None => {
                            i += 1;
                            args.get(i).cloned().ok_or(format!("{name} needs a value"))?
                        }
                    };
                    p.options.insert(name.clone(), value.clone());
                    p.all.entry(name).or_default().push(value);
                } else if flags.contains(&name.as_str()) {
                    // a flag can carry an optional value as --flag=value (render's --loop=2)
                    if let Some(v) = inline {
                        p.options.insert(name.clone(), v);
                    }
                    p.flags.insert(name);
                } else {
                    let mut known: Vec<&str> = values.iter().chain(flags).copied().collect();
                    known.sort();
                    known.dedup();
                    return Err(format!("unknown option {name}{}",
                                       if known.is_empty() { String::new() } else { format!(" (this command takes {})", known.join(", ")) }));
                }
            } else {
                p.positional.push(a.clone());
            }
            i += 1;
        }
        Ok(p)
    }

    pub fn has(&self, flag: &str) -> bool {
        self.flags.contains(flag)
    }

    pub fn value(&self, option: &str) -> Option<&str> {
        self.options.get(option).map(String::as_str)
    }

    /// Every value given for a repeatable option, in order.
    pub fn values(&self, option: &str) -> Vec<String> {
        self.all.get(option).cloned().unwrap_or_default()
    }

    /// The option's value as a number, read as the Mac always has (no surrounding space, `0x` hex
    /// allowed), or an error naming it.
    pub fn double(&self, option: &str) -> Result<Option<f64>, String> {
        self.options.get(option).map(|s| number(option, s)).transpose()
    }

    pub fn int(&self, option: &str) -> Result<Option<i64>, String> {
        self.options.get(option).map(|s| whole_number(option, s)).transpose()
    }
}

/// `s`, the value of `option`, as a finite number.
pub fn number(option: &str, s: &str) -> Result<f64, String> {
    read_number(s).ok_or(format!("{option} takes a number, got \u{201C}{s}\u{201D}"))
}

/// `s`, the value of `option`, as a whole number: an optional sign and decimal digits.
pub fn whole_number(option: &str, s: &str) -> Result<i64, String> {
    s.parse::<i64>().map_err(|_| format!("{option} takes a whole number, got \u{201C}{s}\u{201D}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn options_flags_and_positionals() {
        let a = ParsedArgs::new(&args(&["out.mp4", "--fps", "12", "--loop=2", "--demo=a:1", "--demo", "b:2", "bloom=1", "--defaults",
                                        "--", "--fps"]),
                                &["--fps", "--demo"], &["--loop", "--defaults"]).unwrap();
        assert_eq!(a.positional, args(&["out.mp4", "bloom=1", "--fps"]));
        assert_eq!(a.int("--fps").unwrap(), Some(12));
        assert_eq!(a.double("--loop").unwrap(), Some(2.0));
        assert!(a.has("--loop") && a.has("--defaults"));
        assert_eq!(a.values("--demo"), args(&["a:1", "b:2"]));
        assert_eq!(ParsedArgs::new(&args(&["--nope"]), &["--b"], &["--a"]).unwrap_err(),
                   "unknown option --nope (this command takes --a, --b)");
        assert_eq!(ParsedArgs::new(&args(&["--fps"]), &["--fps"], &[]).unwrap_err(), "--fps needs a value");
    }

    #[test]
    fn numbers_read_as_swift_does() {
        let a = ParsedArgs::new(&args(&["--a= 7", "--b=0x10", "--c=+5", "--d=nan", "--e=1_0"]), &["--a", "--b", "--c", "--d", "--e"], &[])
            .unwrap();
        assert!(a.double("--a").is_err() && a.int("--a").is_err());
        assert_eq!(a.double("--b").unwrap(), Some(16.0));
        assert!(a.int("--b").is_err());
        assert_eq!(a.int("--c").unwrap(), Some(5));
        assert_eq!(a.double("--d").unwrap_err(), "--d takes a number, got \u{201C}nan\u{201D}");
        assert!(a.int("--e").is_err());
    }
}
