//! Swift string extraction, the preprocessor (`#define`, object and function-like) and the lexer.

use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(String),
    Punct(&'static str),
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    /// Where it came from, for error messages and the generated comments: file and line.
    pub file: usize,
    pub line: usize,
}

/// The Metal source held in one Swift file's `static let name = """ ... """` strings, with the
/// Swift escapes undone. Returns (property name, source, line of the first source line).
pub fn swift_strings(text: &str) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i].trim();
        if let Some(rest) = l.strip_prefix("static let ") {
            if let Some((name, tail)) = rest.split_once('=') {
                if tail.trim() == "\"\"\"" {
                    let start = i + 2; // 1-based line of the first source line
                    let mut body = String::new();
                    i += 1;
                    while i < lines.len() && lines[i].trim() != "\"\"\"" {
                        body.push_str(&unescape(lines[i]));
                        body.push('\n');
                        i += 1;
                    }
                    out.push((name.trim().to_string(), body, start));
                }
            }
        }
        i += 1;
    }
    out
}

fn unescape(l: &str) -> String {
    let mut s = String::with_capacity(l.len());
    let mut it = l.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('\\') => s.push('\\'),
                Some('"') => s.push('"'),
                Some('n') => s.push('\n'),
                Some('t') => s.push('\t'),
                Some(o) => {
                    s.push('\\');
                    s.push(o)
                }
                None => s.push('\\'),
            }
        } else {
            s.push(c);
        }
    }
    s
}

const PUNCTS: &[&str] = &[
    "<<=", ">>=", "...", "[[", "->", "::", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=",
    "%=", "&=", "|=", "^=", "+", "-", "*", "/", "%", "<", ">", "=", "!", "~", "&", "|", "^", "?", ":", ";", ",", ".", "(", ")",
    "[", "]", "{", "}", "#",
];

/// Splits source into tokens, dropping comments. `line0` is the line number of the first line.
pub fn lex(src: &str, file: usize, line0: usize) -> Result<Vec<Token>, String> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut line = line0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                if b[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Token { tok: Tok::Ident(src[s..i].to_string()), file, line });
        } else if c.is_ascii_digit() || (c == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit()) {
            let s = i;
            if c == b'0' && i + 1 < b.len() && (b[i + 1] == b'x' || b[i + 1] == b'X') {
                i += 2;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    i += 1;
                }
            } else {
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                    i += 1;
                    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                        i += 1;
                    }
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            while i < b.len() && (b[i] == b'u' || b[i] == b'U' || b[i] == b'f' || b[i] == b'F' || b[i] == b'h') {
                i += 1;
            }
            out.push(Token { tok: Tok::Num(src[s..i].to_string()), file, line });
        } else {
            let rest = &src[i..];
            let p = PUNCTS.iter().find(|p| rest.starts_with(**p)).ok_or_else(|| format!("line {line}: unexpected character {:?}", c as char))?;
            out.push(Token { tok: Tok::Punct(p), file, line });
            i += p.len();
        }
    }
    Ok(out)
}

struct Macro {
    params: Option<Vec<String>>,
    body: Vec<Token>,
}

/// Runs the preprocessor over one source string and lexes it: `#include` lines go, `#define`s are
/// collected (into `macros`, shared across files, in order) and expanded where they're used.
pub fn preprocess(src: &str, file: usize, line0: usize, macros: &mut HashMap<String, (Option<Vec<String>>, Vec<Token>)>) -> Result<Vec<Token>, String> {
    // join continued lines (keeping line numbers right by leaving the newlines out of the
    // directive and padding after it) and pull out the directives
    let mut text = String::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.trim_start().starts_with('#') {
            let mut d = String::new();
            let mut n = 0;
            let mut cur = l;
            loop {
                n += 1;
                if let Some(s) = cur.trim_end().strip_suffix('\\') {
                    d.push_str(s);
                    d.push(' ');
                    i += 1;
                    if i >= lines.len() {
                        break;
                    }
                    cur = lines[i];
                } else {
                    d.push_str(cur);
                    break;
                }
            }
            directive(d.trim(), file, line0 + i + 1 - n, macros)?;
            for _ in 0..n {
                text.push('\n');
            }
            i += 1;
            continue;
        }
        text.push_str(l);
        text.push('\n');
        i += 1;
    }
    let toks = lex(&text, file, line0)?;
    let ms: HashMap<String, Macro> = macros.iter().map(|(k, (p, b))| (k.clone(), Macro { params: p.clone(), body: b.clone() })).collect();
    expand(&toks, &ms, &mut Vec::new())
}

fn directive(d: &str, file: usize, line: usize, macros: &mut HashMap<String, (Option<Vec<String>>, Vec<Token>)>) -> Result<(), String> {
    let body = d[1..].trim_start();
    if body.starts_with("include") || body.starts_with("pragma") {
        return Ok(());
    }
    let Some(rest) = body.strip_prefix("define") else { return Err(format!("line {line}: unsupported directive {d}")) };
    let rest = rest.trim_start();
    let name_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
    let name = rest[..name_end].to_string();
    let after = &rest[name_end..];
    let (params, body) = if let Some(a) = after.strip_prefix('(') {
        let close = a.find(')').ok_or(format!("line {line}: bad macro {name}"))?;
        let ps = a[..close].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        (Some(ps), &a[close + 1..])
    } else {
        (None, after)
    };
    macros.insert(name, (params, lex(body, file, line)?));
    Ok(())
}

fn expand(toks: &[Token], ms: &HashMap<String, Macro>, active: &mut Vec<String>) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if let Tok::Ident(name) = &t.tok {
            if let Some(m) = ms.get(name) {
                if !active.contains(name) {
                    match &m.params {
                        None => {
                            active.push(name.clone());
                            let body = relocate(&m.body, t);
                            out.extend(expand(&body, ms, active)?);
                            active.pop();
                            i += 1;
                            continue;
                        }
                        Some(params) if i + 1 < toks.len() && toks[i + 1].tok == Tok::Punct("(") => {
                            // collect the arguments, split on top-level commas
                            let mut args: Vec<Vec<Token>> = vec![vec![]];
                            let mut depth = 0;
                            let mut j = i + 2;
                            loop {
                                let a = toks.get(j).ok_or(format!("line {}: unclosed macro call {name}", t.line))?;
                                match a.tok {
                                    Tok::Punct("(") | Tok::Punct("[") | Tok::Punct("[[") | Tok::Punct("{") => depth += 1,
                                    Tok::Punct(")") | Tok::Punct("]") | Tok::Punct("}") if depth > 0 => depth -= 1,
                                    Tok::Punct(")") => break,
                                    Tok::Punct(",") if depth == 0 => {
                                        args.push(vec![]);
                                        j += 1;
                                        continue;
                                    }
                                    _ => {}
                                }
                                if a.tok == Tok::Punct("[[") {
                                    depth += 1; // closes with two ]
                                }
                                args.last_mut().unwrap().push(a.clone());
                                j += 1;
                            }
                            if args.len() != params.len() {
                                return Err(format!("line {}: macro {name} takes {} arguments", t.line, params.len()));
                            }
                            let args: Vec<Vec<Token>> = args.iter().map(|a| expand(a, ms, active)).collect::<Result<_, _>>()?;
                            let mut body = Vec::new();
                            for bt in relocate(&m.body, t) {
                                if let Tok::Ident(n) = &bt.tok {
                                    if let Some(k) = params.iter().position(|p| p == n) {
                                        body.extend(args[k].iter().cloned());
                                        continue;
                                    }
                                }
                                body.push(bt);
                            }
                            active.push(name.clone());
                            out.extend(expand(&body, ms, active)?);
                            active.pop();
                            i = j + 1;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
        }
        out.push(t.clone());
        i += 1;
    }
    Ok(out)
}

/// A macro's tokens placed at the use site, so errors point at the use.
fn relocate(body: &[Token], at: &Token) -> Vec<Token> {
    body.iter().map(|b| Token { tok: b.tok.clone(), file: at.file, line: at.line }).collect()
}
