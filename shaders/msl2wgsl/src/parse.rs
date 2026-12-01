//! A recursive-descent parser for the Metal subset in `ast`.

use crate::ast::*;
use crate::lex::{Tok, Token};
use std::collections::HashSet;

pub struct Parser<'a> {
    t: &'a [Token],
    i: usize,
    pub structs: HashSet<String>,
    /// integer constants, usable as array sizes
    pub int_consts: std::collections::HashMap<String, usize>,
    pub file_names: &'a [String],
}

type R<T> = Result<T, String>;

pub fn scalar_type(name: &str) -> Option<Type> {
    let (base, n) = match name.find(|c: char| c.is_ascii_digit()) {
        Some(k) => (&name[..k], name[k..].parse::<u8>().ok()?),
        None => (name, 1),
    };
    let sc = match base {
        "float" | "half" => Sc::F32,
        "int" | "short" | "char" => Sc::I32,
        "uint" | "ushort" | "uchar" => Sc::U32,
        "bool" => Sc::Bool,
        _ => return None,
    };
    match n {
        1 => Some(Type::Scalar(sc)),
        2..=4 => Some(Type::Vector(sc, n)),
        _ => None,
    }
}

/// `float3x3` and the like, which WGSL has but the translator doesn't handle.
fn is_matrix(name: &str) -> bool {
    let Some(rest) = ["float", "half"].iter().find_map(|b| name.strip_prefix(b)) else { return false };
    let b = rest.as_bytes();
    b.len() == 3 && b[0].is_ascii_digit() && b[1] == b'x' && b[2].is_ascii_digit()
}

impl<'a> Parser<'a> {
    pub fn new(t: &'a [Token], file_names: &'a [String]) -> Self {
        Parser { t, i: 0, structs: HashSet::new(), int_consts: Default::default(), file_names }
    }

    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i).map(|t| &t.tok)
    }
    fn peek_at(&self, k: usize) -> Option<&Tok> {
        self.t.get(self.i + k).map(|t| &t.tok)
    }
    fn line(&self) -> usize {
        self.t.get(self.i).or(self.t.last()).map_or(0, |t| t.line)
    }
    fn file(&self) -> usize {
        self.t.get(self.i).or(self.t.last()).map_or(0, |t| t.file)
    }
    fn err<T>(&self, msg: &str) -> R<T> {
        let near: Vec<String> = self.t[self.i.min(self.t.len())..].iter().take(8).map(|t| tok_text(&t.tok)).collect();
        let f = self.file_names.get(self.file()).map_or("?", |s| s.as_str());
        Err(format!("{f}:{}: {msg} (near `{}`)", self.line(), near.join(" ")))
    }
    fn is(&self, p: &str) -> bool {
        matches!(self.peek(), Some(Tok::Punct(q)) if *q == p)
    }
    fn is_ident(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(q)) if q == s)
    }
    fn eat(&mut self, p: &str) -> bool {
        if self.is(p) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, p: &str) -> R<()> {
        if self.eat(p) {
            Ok(())
        } else {
            self.err(&format!("expected `{p}`"))
        }
    }
    fn ident(&mut self) -> R<String> {
        match self.peek() {
            Some(Tok::Ident(s)) => {
                let s = s.clone();
                self.i += 1;
                Ok(s)
            }
            _ => self.err("expected a name"),
        }
    }

    /// `[[ ... ]]`, returned as text
    fn attr(&mut self) -> R<Option<String>> {
        if !self.eat("[[") {
            return Ok(None);
        }
        let mut s = String::new();
        while !(self.is("]") && matches!(self.peek_at(1), Some(Tok::Punct("]")))) {
            let Some(t) = self.peek().cloned() else { return self.err("unclosed attribute") };
            s.push_str(&tok_text(&t));
            self.i += 1;
        }
        self.i += 2;
        Ok(Some(s))
    }

    fn is_type_name(&self, k: usize) -> bool {
        match self.peek_at(k) {
            Some(Tok::Ident(s)) => scalar_type(s).is_some() || self.structs.contains(s) || matches!(s.as_str(), "void" | "texture2d" | "sampler"),
            _ => false,
        }
    }

    fn base_type(&mut self) -> R<Type> {
        let name = self.ident()?;
        if let Some(t) = scalar_type(&name) {
            return Ok(t);
        }
        match name.as_str() {
            "void" => Ok(Type::Void),
            "sampler" => Ok(Type::Sampler),
            "texture2d" => {
                self.expect("<")?;
                let elem = self.ident()?;
                let Some(sc) = scalar_type(&elem).and_then(|t| t.sc()) else { return self.err("bad texture element type") };
                let mut write = false;
                if self.eat(",") {
                    let a = self.ident()?;
                    self.expect("::")?;
                    let mode = self.ident()?;
                    if a != "access" {
                        return self.err("expected access::");
                    }
                    write = mode == "write";
                }
                self.expect(">")?;
                Ok(Type::Texture { sc, write })
            }
            s if self.structs.contains(s) => Ok(Type::Struct(s.to_string())),
            s => {
                self.i -= 1;
                self.err(if is_matrix(s) { "matrices aren't supported" } else { "unknown type" })
            }
        }
    }

    fn dims(&mut self) -> R<Vec<Option<usize>>> {
        let mut d = Vec::new();
        while self.eat("[") {
            if self.eat("]") {
                d.push(None);
                continue;
            }
            match self.peek() {
                Some(Tok::Ident(c)) if self.int_consts.contains_key(c) => {
                    let n = self.int_consts[c];
                    self.i += 1;
                    d.push(Some(n));
                }
                Some(Tok::Num(n)) => {
                    let Ok(n) = n.trim_end_matches(['u', 'U']).parse() else { return self.err("bad array size") };
                    self.i += 1;
                    d.push(Some(n));
                }
                _ => return self.err("array sizes must be numbers"),
            }
            self.expect("]")?;
        }
        Ok(d)
    }

    pub fn items(&mut self) -> R<Vec<Item>> {
        let mut out = Vec::new();
        while self.i < self.t.len() {
            if self.is_ident("using") {
                while !self.eat(";") {
                    if self.i >= self.t.len() {
                        return self.err("expected `;`");
                    }
                    self.i += 1;
                }
                continue;
            }
            if self.is_ident("struct") {
                out.push(Item::Struct(self.struct_def()?));
                continue;
            }
            let line = self.line();
            let file = self.file();
            let mut stage = Stage::Plain;
            let mut konst = false;
            loop {
                match self.peek() {
                    Some(Tok::Ident(s)) if s == "static" || s == "inline" || s == "constexpr" => {}
                    Some(Tok::Ident(s)) if s == "constant" || s == "const" => konst = true,
                    Some(Tok::Ident(s)) if s == "fragment" => stage = Stage::Fragment,
                    Some(Tok::Ident(s)) if s == "kernel" => stage = Stage::Kernel,
                    Some(Tok::Ident(s)) if s == "vertex" => stage = Stage::Vertex,
                    _ => break,
                }
                self.i += 1;
            }
            let ty = self.base_type()?;
            let name = self.ident()?;
            if self.eat("(") {
                let params = self.params()?;
                if self.eat(";") {
                    continue; // a prototype
                }
                let body = self.block()?;
                out.push(Item::Func(Func { stage, ret: ty, name, params, body, file, line }));
            } else {
                if !konst {
                    return self.err("globals must be `constant`");
                }
                let mut name = name;
                loop {
                    let dims = self.dims()?;
                    self.expect("=")?;
                    let init = self.initializer()?;
                    if let (Expr::Num(n), true) = (&init, dims.is_empty()) {
                        if let Ok(v) = n.trim_end_matches(['u', 'U']).parse::<usize>() {
                            self.int_consts.insert(name.clone(), v);
                        }
                    }
                    out.push(Item::Global(Global { ty: ty.clone(), name, dims, init }));
                    if !self.eat(",") {
                        break;
                    }
                    name = self.ident()?;
                }
                self.expect(";")?;
            }
        }
        Ok(out)
    }

    fn struct_def(&mut self) -> R<StructDef> {
        self.i += 1;
        let name = self.ident()?;
        self.structs.insert(name.clone());
        self.expect("{")?;
        let mut fields = Vec::new();
        while !self.eat("}") {
            let ty = self.base_type()?;
            loop {
                let fname = self.ident()?;
                let dims = self.dims()?;
                if !dims.is_empty() {
                    return self.err("array fields aren't supported");
                }
                let attr = self.attr()?;
                let default = if self.eat("=") { Some(self.assign_expr()?) } else { None };
                fields.push(Field { ty: ty.clone(), name: fname, attr, default });
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(";")?;
        }
        self.expect(";")?;
        Ok(StructDef { name, fields })
    }

    fn params(&mut self) -> R<Vec<Param>> {
        let mut ps = Vec::new();
        if self.eat(")") {
            return Ok(ps);
        }
        loop {
            let mut space = None;
            loop {
                match self.peek() {
                    Some(Tok::Ident(s)) if s == "constant" || s == "device" || s == "thread" => space = Some(s.clone()),
                    Some(Tok::Ident(s)) if s == "const" => {}
                    _ => break,
                }
                self.i += 1;
            }
            let ty = self.base_type()?;
            let mut pointer = false;
            let mut by_ref = false;
            if self.eat("&") {
                by_ref = true;
            } else if self.eat("*") {
                pointer = true;
            }
            let name = self.ident()?;
            let attr = self.attr()?;
            let pass = match (space.as_deref(), &ty) {
                (_, Type::Texture { .. }) | (_, Type::Sampler) => Pass::Resource,
                (Some("constant"), _) | (Some("device"), _) => Pass::Resource,
                (Some("thread"), _) if by_ref || pointer => Pass::Thread,
                (None, _) if by_ref || pointer => Pass::Thread,
                _ => Pass::Value,
            };
            ps.push(Param { ty, pass, pointer, name, attr });
            if self.eat(")") {
                return Ok(ps);
            }
            self.expect(",")?;
        }
    }

    fn block(&mut self) -> R<Vec<Stmt>> {
        self.expect("{")?;
        // a local constant sizes arrays only in its own block, not in later functions
        let outer = self.int_consts.clone();
        let mut out = Vec::new();
        while !self.eat("}") {
            if self.i >= self.t.len() {
                return self.err("unclosed `{`");
            }
            out.push(self.stmt()?);
        }
        self.int_consts = outer;
        Ok(out)
    }

    fn is_decl_start(&self) -> bool {
        let mut k = 0;
        while let Some(Tok::Ident(s)) = self.peek_at(k) {
            if s == "const" || s == "constexpr" || s == "thread" {
                k += 1;
            } else {
                break;
            }
        }
        if !self.is_type_name(k) {
            return false;
        }
        // the type, possibly with template arguments, then a name
        let mut j = k + 1;
        if matches!(self.peek_at(j), Some(Tok::Punct("<"))) {
            while !matches!(self.peek_at(j), Some(Tok::Punct(">")) | None) {
                j += 1;
            }
            j += 1;
        }
        matches!(self.peek_at(j), Some(Tok::Ident(_)))
    }

    fn stmt(&mut self) -> R<Stmt> {
        let line = self.line();
        if self.is("{") {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.eat(";") {
            return Ok(Stmt::Empty);
        }
        if let Some(Tok::Ident(k)) = self.peek() {
            match k.as_str() {
                "if" => {
                    self.i += 1;
                    self.expect("(")?;
                    let c = self.expr()?;
                    self.expect(")")?;
                    let then = Box::new(self.stmt()?);
                    let els = if self.is_ident("else") {
                        self.i += 1;
                        Some(Box::new(self.stmt()?))
                    } else {
                        None
                    };
                    return Ok(Stmt::If(c, then, els, line));
                }
                "for" => {
                    self.i += 1;
                    self.expect("(")?;
                    let init = if self.eat(";") {
                        None
                    } else if self.is_decl_start() {
                        Some(Box::new(self.decl()?))
                    } else {
                        let e = self.expr()?;
                        self.expect(";")?;
                        Some(Box::new(Stmt::Expr(e, line)))
                    };
                    let cond = if self.is(";") { None } else { Some(self.expr()?) };
                    self.expect(";")?;
                    let mut step = Vec::new();
                    while !self.eat(")") {
                        step.push(self.assign_expr()?);
                        self.eat(",");
                    }
                    let body = Box::new(self.stmt()?);
                    return Ok(Stmt::For { init, cond, step, body, line });
                }
                "while" => {
                    self.i += 1;
                    self.expect("(")?;
                    let c = self.expr()?;
                    self.expect(")")?;
                    return Ok(Stmt::While(c, Box::new(self.stmt()?), line));
                }
                "do" => {
                    self.i += 1;
                    let body = Box::new(self.stmt()?);
                    if !self.is_ident("while") {
                        return self.err("expected while");
                    }
                    self.i += 1;
                    self.expect("(")?;
                    let c = self.expr()?;
                    self.expect(")")?;
                    self.expect(";")?;
                    return Ok(Stmt::DoWhile(body, c, line));
                }
                "switch" => {
                    self.i += 1;
                    self.expect("(")?;
                    let e = self.expr()?;
                    self.expect(")")?;
                    self.expect("{")?;
                    let mut cases: Vec<(Vec<Option<Expr>>, Vec<Stmt>)> = Vec::new();
                    while !self.eat("}") {
                        if self.is_ident("case") {
                            self.i += 1;
                            let v = self.ternary()?;
                            self.expect(":")?;
                            cases.push((vec![Some(v)], vec![]));
                        } else if self.is_ident("default") {
                            self.i += 1;
                            self.expect(":")?;
                            cases.push((vec![None], vec![]));
                        } else {
                            if cases.is_empty() {
                                return self.err("statement before the first case");
                            }
                            let s = self.stmt()?;
                            cases.last_mut().unwrap().1.push(s);
                        }
                    }
                    return Ok(Stmt::Switch(e, cases, line));
                }
                "return" => {
                    self.i += 1;
                    if self.eat(";") {
                        return Ok(Stmt::Return(None, line));
                    }
                    let e = self.expr()?;
                    self.expect(";")?;
                    return Ok(Stmt::Return(Some(e), line));
                }
                "break" => {
                    self.i += 1;
                    self.expect(";")?;
                    return Ok(Stmt::Break);
                }
                "continue" => {
                    self.i += 1;
                    self.expect(";")?;
                    return Ok(Stmt::Continue);
                }
                "discard_fragment" => {
                    self.i += 1;
                    self.expect("(")?;
                    self.expect(")")?;
                    self.expect(";")?;
                    return Ok(Stmt::Discard);
                }
                "constexpr" if matches!(self.peek_at(1), Some(Tok::Ident(s)) if s == "sampler") => {
                    self.i += 2;
                    let name = self.ident()?;
                    self.expect("(")?;
                    let mut args = Vec::new();
                    while !self.eat(")") {
                        // one property, which may hold parentheses (`max_anisotropy(4)`)
                        let mut a = String::new();
                        let mut depth = 0;
                        while depth > 0 || (!self.is(",") && !self.is(")")) {
                            let Some(t) = self.peek() else { return self.err("unclosed sampler") };
                            match t {
                                Tok::Punct("(") => depth += 1,
                                Tok::Punct(")") => depth -= 1,
                                _ => {}
                            }
                            a.push_str(&tok_text(t));
                            self.i += 1;
                        }
                        args.push(a);
                        self.eat(",");
                    }
                    self.expect(";")?;
                    return Ok(Stmt::Sampler { name, args, line });
                }
                _ => {}
            }
        }
        if self.is_decl_start() {
            return self.decl();
        }
        let e = self.expr()?;
        self.expect(";")?;
        Ok(Stmt::Expr(e, line))
    }

    fn decl(&mut self) -> R<Stmt> {
        let line = self.line();
        let mut konst = false;
        while let Some(Tok::Ident(s)) = self.peek() {
            if s == "const" || s == "constexpr" {
                konst = true;
            } else if s != "thread" {
                break;
            }
            self.i += 1;
        }
        let ty = self.base_type()?;
        let mut vars = Vec::new();
        loop {
            let name = self.ident()?;
            let dims = self.dims()?;
            let init = if self.eat("=") { Some(self.initializer()?) } else { None };
            if let (true, Some(Expr::Num(n)), true) = (konst, &init, dims.is_empty()) {
                if let Ok(v) = n.trim_end_matches(['u', 'U']).parse::<usize>() {
                    self.int_consts.insert(name.clone(), v);
                }
            }
            vars.push(Declarator { name, dims, init });
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")?;
        Ok(Stmt::Decl { ty, konst, vars, line })
    }

    fn initializer(&mut self) -> R<Expr> {
        if self.eat("{") {
            let mut items = Vec::new();
            while !self.eat("}") {
                items.push(self.initializer()?);
                if !self.eat(",") {
                    self.expect("}")?;
                    break;
                }
            }
            return Ok(Expr::List(items));
        }
        self.assign_expr()
    }

    pub fn expr(&mut self) -> R<Expr> {
        let e = self.assign_expr()?;
        if self.is(",") {
            return self.err("the comma operator isn't supported");
        }
        Ok(e)
    }

    fn assign_expr(&mut self) -> R<Expr> {
        let lhs = self.ternary()?;
        for op in ["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="] {
            if self.eat(op) {
                let rhs = self.assign_expr()?;
                return Ok(Expr::Assign(op_static(op), Box::new(lhs), Box::new(rhs)));
            }
        }
        Ok(lhs)
    }

    fn ternary(&mut self) -> R<Expr> {
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.assign_expr()?;
            self.expect(":")?;
            let b = self.assign_expr()?;
            return Ok(Expr::Ternary(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }

    fn binary(&mut self, level: usize) -> R<Expr> {
        const LEVELS: &[&[&str]] = &[&["||"], &["&&"], &["|"], &["^"], &["&"], &["==", "!="], &["<", ">", "<=", ">="], &["<<", ">>"], &["+", "-"], &["*", "/", "%"]];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut l = self.binary(level + 1)?;
        'outer: loop {
            for op in LEVELS[level] {
                if self.is(op) {
                    self.i += 1;
                    let r = self.binary(level + 1)?;
                    l = Expr::Binary(op_static(op), Box::new(l), Box::new(r));
                    continue 'outer;
                }
            }
            return Ok(l);
        }
    }

    fn unary(&mut self) -> R<Expr> {
        for op in ["-", "+", "!", "~", "++", "--"] {
            if self.is(op) {
                self.i += 1;
                let e = self.unary()?;
                return Ok(Expr::Unary(op_static(op), Box::new(e)));
            }
        }
        // a C cast: `(float)x`
        if self.is("(") && self.is_type_name(1) && matches!(self.peek_at(2), Some(Tok::Punct(")"))) {
            self.i += 1;
            let ty = self.base_type()?;
            self.expect(")")?;
            let e = self.unary()?;
            return Ok(Expr::Cast(ty, Box::new(e)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.eat(".") {
                let name = self.ident()?;
                if self.eat("(") {
                    let args = self.args()?;
                    e = Expr::Method(Box::new(e), name, args);
                } else {
                    e = Expr::Member(Box::new(e), name);
                }
            } else if self.eat("[") {
                let idx = self.expr()?;
                self.expect("]")?;
                e = Expr::Index(Box::new(e), Box::new(idx));
            } else if self.is("++") || self.is("--") {
                let op = if self.eat("++") { "++" } else {
                    self.i += 1;
                    "--"
                };
                e = Expr::Postfix(op, Box::new(e));
            } else {
                return Ok(e);
            }
        }
    }

    fn args(&mut self) -> R<Vec<Expr>> {
        let mut a = Vec::new();
        if self.eat(")") {
            return Ok(a);
        }
        loop {
            a.push(self.assign_expr()?);
            if self.eat(")") {
                return Ok(a);
            }
            self.expect(",")?;
        }
    }

    fn primary(&mut self) -> R<Expr> {
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.i += 1;
                Ok(Expr::Num(n))
            }
            Some(Tok::Ident(s)) => {
                if is_matrix(&s) {
                    return self.err("matrices aren't supported");
                }
                self.i += 1;
                if s == "true" || s == "false" {
                    return Ok(Expr::Bool(s == "true"));
                }
                if self.eat("::") {
                    let rest = self.ident()?;
                    let full = format!("{s}::{rest}");
                    // `fast::sin(x)` and `precise::sin(x)` are plain calls
                    if (s == "fast" || s == "precise" || s == "metal") && self.eat("(") {
                        let args = self.args()?;
                        return Ok(Expr::Call(rest, args));
                    }
                    return Ok(Expr::Scoped(full));
                }
                if self.eat("(") {
                    let args = self.args()?;
                    return Ok(Expr::Call(s, args));
                }
                Ok(Expr::Ident(s))
            }
            Some(Tok::Punct("(")) => {
                self.i += 1;
                let e = self.expr()?;
                self.expect(")")?;
                Ok(e)
            }
            _ => self.err("expected an expression"),
        }
    }
}

fn op_static(op: &str) -> &'static str {
    const ALL: &[&str] = &[
        "<<=", ">>=", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "+", "-",
        "*", "/", "%", "<", ">", "=", "!", "~", "&", "|", "^",
    ];
    ALL.iter().find(|o| **o == op).copied().unwrap()
}

pub fn tok_text(t: &Tok) -> String {
    match t {
        Tok::Ident(s) | Tok::Num(s) => s.clone(),
        Tok::Punct(p) => p.to_string(),
    }
}
