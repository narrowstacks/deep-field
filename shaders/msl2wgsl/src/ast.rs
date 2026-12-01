//! The Metal subset the shaders use, as a tree.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sc {
    Bool,
    I32,
    U32,
    F32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Void,
    Scalar(Sc),
    Vector(Sc, u8),
    Struct(String),
    /// element type and length (None: taken from the initializer)
    Array(Box<Type>, Option<usize>),
    Texture { sc: Sc, write: bool },
    Sampler,
}

impl Type {
    pub fn sc(&self) -> Option<Sc> {
        match self {
            Type::Scalar(s) | Type::Vector(s, _) => Some(*s),
            _ => None,
        }
    }
    pub fn width(&self) -> u8 {
        match self {
            Type::Vector(_, n) => *n,
            _ => 1,
        }
    }
    pub fn is_numeric(&self) -> bool {
        matches!(self, Type::Scalar(_) | Type::Vector(..))
    }
    pub fn with_sc(&self, s: Sc) -> Type {
        match self {
            Type::Vector(_, n) => Type::Vector(s, *n),
            _ => Type::Scalar(s),
        }
    }
}

/// How a parameter is passed.
#[derive(Clone, Debug, PartialEq)]
pub enum Pass {
    Value,
    /// `thread T&`, `thread T*`: a pointer into the caller's function memory
    Thread,
    /// `constant T&`, `constant T*`, `device T*`, textures, samplers: a resource. Dropped in WGSL;
    /// the function reads the global the caller passed.
    Resource,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub ty: Type,
    pub pass: Pass,
    /// `constant T*`, `thread const T*`: indexed like an array
    pub pointer: bool,
    pub name: String,
    pub attr: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Expr {
    /// a literal as written
    Num(String),
    Bool(bool),
    Ident(String),
    /// function, builtin or constructor call by name, with any template argument (`as_type<uint>`)
    Call(String, Vec<Expr>),
    Method(Box<Expr>, String, Vec<Expr>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Unary(&'static str, Box<Expr>),
    /// `x++`, `x--`
    Postfix(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Assign(&'static str, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Cast(Type, Box<Expr>),
    /// `{ a, b }`
    List(Vec<Expr>),
    /// `filter::linear` and friends, inside sampler declarations
    Scoped(String),
}

#[derive(Clone, Debug)]
pub struct Declarator {
    pub name: String,
    /// array dimensions, outermost first; None = inferred from the initializer
    pub dims: Vec<Option<usize>>,
    pub init: Option<Expr>,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Decl { ty: Type, konst: bool, vars: Vec<Declarator>, line: usize },
    Sampler { name: String, args: Vec<String>, line: usize },
    Expr(Expr, usize),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>, usize),
    For { init: Option<Box<Stmt>>, cond: Option<Expr>, step: Vec<Expr>, body: Box<Stmt>, line: usize },
    While(Expr, Box<Stmt>, usize),
    DoWhile(Box<Stmt>, Expr, usize),
    Switch(Expr, Vec<(Vec<Option<Expr>>, Vec<Stmt>)>, usize),
    Return(Option<Expr>, usize),
    Break,
    Continue,
    Discard,
    Block(Vec<Stmt>),
    Empty,
}

#[derive(Clone, Debug)]
pub enum Stage {
    Plain,
    Fragment,
    Kernel,
    Vertex,
}

#[derive(Clone, Debug)]
pub struct Func {
    pub stage: Stage,
    pub ret: Type,
    pub name: String,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
    pub file: usize,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub ty: Type,
    pub name: String,
    pub attr: Option<String>,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug)]
pub struct Global {
    pub ty: Type,
    pub name: String,
    pub dims: Vec<Option<usize>>,
    pub init: Expr,
}

#[derive(Clone, Debug)]
pub enum Item {
    Struct(StructDef),
    Func(Func),
    Global(Global),
}
