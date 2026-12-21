//! SWBL lexer, AST and parser.

use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------- source positions

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone)]
pub struct Source {
    pub path: String,
    pub text: String,
}

impl Source {
    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let before = &self.text[..pos.min(self.text.len())];
        let line = before.matches('\n').count() + 1;
        let col = before.len() - before.rfind('\n').map(|p| p + 1).unwrap_or(0) + 1;
        (line, col)
    }
}

/// A compile error pointing into a source file.
#[derive(Debug, Clone)]
pub struct Diag {
    pub src: Option<Rc<Source>>,
    pub span: Span,
    pub msg: String,
    pub warning: bool,
}

impl Diag {
    pub fn new(src: &Rc<Source>, span: Span, msg: impl Into<String>) -> Self {
        Diag { src: Some(src.clone()), span, msg: msg.into(), warning: false }
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.warning { "warning" } else { "error" };
        let Some(src) = &self.src else { return write!(f, "{kind}: {}", self.msg) };
        let (line, col) = src.line_col(self.span.start);
        writeln!(f, "{kind}: {}", self.msg)?;
        writeln!(f, "  --> {}:{line}:{col}", src.path)?;
        if let Some(text) = src.text.lines().nth(line - 1) {
            let width = (self.span.end.max(self.span.start + 1) - self.span.start).min(text.len().saturating_sub(col - 1)).max(1);
            writeln!(f, "   | {text}")?;
            write!(f, "   | {}{}", " ".repeat(col - 1), "^".repeat(width))?;
        }
        Ok(())
    }
}

impl std::error::Error for Diag {}

pub type PResult<T> = Result<T, Diag>;

// ---------------------------------------------------------------- tokens

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    Color(String),
    Sym(&'static str),
    Eof,
}

impl fmt::Display for Tok {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tok::Ident(s) => write!(f, "`{s}`"),
            Tok::Num(n) => write!(f, "number {n}"),
            Tok::Str(_) => write!(f, "string"),
            Tok::Color(c) => write!(f, "colour #{c}"),
            Tok::Sym(s) => write!(f, "`{s}`"),
            Tok::Eof => write!(f, "end of file"),
        }
    }
}

const SYMS: &[&str] = &[
    "->", "..", "==", "!=", "<=", ">=", "&&", "||", "(", ")", "[", "]", "{", "}", ",", ".", "=", "+", "-", "*", "/", "%", "^", ":", ";", "<", ">", "!",
];

pub fn lex(src: &Rc<Source>) -> PResult<Vec<(Tok, Span)>> {
    let s = src.text.as_str();
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if s[i..].starts_with("//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if s[i..].starts_with("/*") {
            match s[i + 2..].find("*/") {
                Some(e) => i += e + 4,
                None => return Err(Diag::new(src, Span { start: i, end: i + 2 }, "unterminated comment")),
            }
            continue;
        }
        let st = i;
        if s[i..].starts_with("\"\"\"") {
            let Some(e) = s[i + 3..].find("\"\"\"") else {
                return Err(Diag::new(src, Span { start: i, end: i + 3 }, "unterminated \"\"\" string"));
            };
            let mut body = &s[i + 3..i + 3 + e];
            // A leading newline right after """ is not part of the string.
            body = body.strip_prefix("\r\n").or_else(|| body.strip_prefix('\n')).unwrap_or(body);
            out.push((Tok::Str(body.to_string()), Span { start: st, end: i + 6 + e }));
            i += 6 + e;
            continue;
        }
        if c == b'"' {
            let mut v = String::new();
            i += 1;
            loop {
                if i >= b.len() || b[i] == b'\n' {
                    return Err(Diag::new(src, Span { start: st, end: i }, "unterminated string"));
                }
                let ch = s[i..].chars().next().unwrap();
                if ch == '"' {
                    i += 1;
                    break;
                }
                if ch == '\\' && i + 1 < b.len() {
                    let e = b[i + 1] as char;
                    v.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                    i += 2;
                    continue;
                }
                v.push(ch);
                i += ch.len_utf8();
            }
            out.push((Tok::Str(v), Span { start: st, end: i }));
            continue;
        }
        if c == b'#' {
            i += 1;
            while i < b.len() && b[i].is_ascii_hexdigit() {
                i += 1;
            }
            // The game writes colours as hex without leading zeros (#71BD = #0071BD); keep the text.
            let hex = &s[st + 1..i];
            if hex.is_empty() || hex.len() > 8 {
                return Err(Diag::new(src, Span { start: st, end: i }, "colour must be #RRGGBB or #RRGGBBAA"));
            }
            out.push((Tok::Color(hex.to_string()), Span { start: st, end: i }));
            continue;
        }
        if c.is_ascii_digit() {
            // A number, unless letters/underscores follow: then an identifier like `01_block`.
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            if s[i..j].contains('_') {
                out.push((Tok::Ident(s[i..j].to_string()), Span { start: st, end: j }));
                i = j;
                continue;
            }
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                let mut j = i + 1;
                if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
                    j += 1;
                }
                if j < b.len() && b[j].is_ascii_digit() {
                    i = j;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let v: f64 = s[st..i].parse().map_err(|_| Diag::new(src, Span { start: st, end: i }, "bad number"))?;
            out.push((Tok::Num(v), Span { start: st, end: i }));
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push((Tok::Ident(s[st..i].to_string()), Span { start: st, end: i }));
            continue;
        }
        match SYMS.iter().find(|p| s[i..].starts_with(**p)) {
            Some(p) => {
                i += p.len();
                out.push((Tok::Sym(p), Span { start: st, end: i }));
            }
            None => {
                let ch = s[i..].chars().next().unwrap();
                return Err(Diag::new(src, Span { start: i, end: i + ch.len_utf8() }, format!("unexpected character `{ch}`")));
            }
        }
    }
    out.push((Tok::Eof, Span { start: s.len(), end: s.len() }));
    Ok(out)
}

// ---------------------------------------------------------------- AST

#[derive(Debug, Clone)]
pub enum ExprKind {
    Num(f64),
    Str(String),
    Color(String),
    Ident(String),
    /// `(a, b, c)`; one element without a comma is just grouping.
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Range(Box<Expr>, Box<Expr>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Name(String, Span),
    Tuple(Vec<Pattern>),
}

/// `name` or `name[index]`.
#[derive(Debug, Clone)]
pub struct Target {
    pub name: String,
    pub index: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Orient {
    pub facing: Option<Expr>,
    pub up: Option<Expr>,
    /// `rot "1,0,0,0,1,0,0,0,1"`: the game's matrix text, for exact copies.
    pub raw: Option<(String, Span)>,
    /// `rot default`: no `r` attribute, the game's default orientation for the part. The game
    /// tells it apart from an explicit identity matrix (wheels and some engine blocks differ).
    pub default_rot: bool,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    PaintDefault(String, Span),
    Let(String, Expr),
    Fill { part: String, part_span: Span, from: Expr, to: Expr, orient: Orient, paint: Option<String> },
    /// `loft along z part block paint #fff hollow 1 { at -30 ellipse(1.5, 1.5)  at 0 rect(4, 3) }`:
    /// a solid built from cross-sections (see `shape.rs`).
    Loft {
        axis: String,
        axis_span: Span,
        part: String,
        part_span: Span,
        paint: Option<String>,
        hollow: Option<Expr>,
        /// `skip from a to b`: boxes (in vehicle voxels) left empty: doors, windows.
        skips: Vec<(Expr, Expr)>,
        /// (position along the axis, shape call such as `ellipse(w, h, offset)`).
        sections: Vec<(Expr, Expr)>,
    },
    Place {
        target: Option<Target>,
        part: String,
        part_span: Span,
        at: Expr,
        orient: Orient,
        paint: Option<String>,
        props: Vec<(String, Span, Expr)>,
        /// `nochild`: a multi-body part placed without its child half (old saves).
        nochild: bool,
    },
    PlaceMc {
        target: Option<Target>,
        mc: String,
        mc_span: Span,
        at: Expr,
        orient: Orient,
        paint: Option<String>,
        props: Vec<(String, Span, Expr)>,
    },
    For { pat: Pattern, iter: Expr, body: Vec<Stmt> },
    Wire { from: Expr, to: Expr, span: Span },
    /// `link number (x, y, z) (x, y, z)`: a raw link between two voxels, written as is.
    Link { ty: String, ty_span: Span, a: Expr, b: Expr },
    /// `allow overlaps`: overlapping parts are warnings (old saves have them), not errors.
    Allow(String, Span),
    /// `on pivot { ... }`: parts on the child body of a multi-body part.
    On { targets: Vec<Expr>, body: Vec<Stmt> },
    /// `child paint #.. { props }` inside `on`: paint and properties of the child half itself.
    Child { of: Option<Expr>, at: Option<Expr>, orient: Orient, paint: Option<String>, props: Vec<(String, Span, Expr)>, span: Span },
    /// `body { ... }`: a separate body (joined to others by connectors, or free).
    Body { body: Vec<Stmt> },
}

#[derive(Debug, Clone)]
pub enum McStmt {
    Port { input: bool, ty: String, ty_span: Span, target: Target, at: Expr },
    Property { ty: String, name: String, span: Span, value: Expr, extra: Vec<(String, Expr)> },
    Script { code: ScriptCode, inputs: Vec<(String, Span, Option<Expr>)>, span: Span },
    Let(String, Expr),
    For { pat: Pattern, iter: Expr, body: Vec<McStmt> },
    Assign { target: Target, value: Expr },
}

#[derive(Debug, Clone)]
pub enum ScriptCode {
    Inline(String),
    File(String, Span),
}

#[derive(Debug, Clone)]
pub enum Item {
    Graph(Box<swb_vehicle::Microcontroller>),
    /// `import "x.swmc" as name`, or a game microcontroller file: `import "x.xml" as name`.
    Import { path: String, alias: Option<String>, span: Span },
    Vehicle { name: String, body: Vec<Stmt>, span: Span },
    Mc { name: String, width: Expr, length: Expr, body: Vec<McStmt>, span: Span },
}

// ---------------------------------------------------------------- parser

pub struct Parser {
    toks: Vec<(Tok, Span)>,
    i: usize,
    pub src: Rc<Source>,
}

impl Parser {
    pub fn new(src: Rc<Source>) -> PResult<Self> {
        Ok(Parser { toks: lex(&src)?, i: 0, src })
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.i].0
    }
    fn peek_at(&self, k: usize) -> &Tok {
        &self.toks[(self.i + k).min(self.toks.len() - 1)].0
    }
    fn span(&self) -> Span {
        self.toks[self.i].1
    }
    fn prev_end(&self) -> usize {
        if self.i == 0 { 0 } else { self.toks[self.i - 1].1.end }
    }
    fn bump(&mut self) -> (Tok, Span) {
        let t = self.toks[self.i].clone();
        if self.i < self.toks.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn err<T>(&self, msg: impl Into<String>) -> PResult<T> {
        Err(Diag::new(&self.src, self.span(), msg))
    }
    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Ident(x) if x == k)
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        if self.is_sym(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn expect_sym(&mut self, s: &str) -> PResult<Span> {
        if self.is_sym(s) {
            Ok(self.bump().1)
        } else {
            self.err(format!("expected `{s}`, found {}", self.peek()))
        }
    }
    fn expect_kw(&mut self, k: &str) -> PResult<Span> {
        if self.is_kw(k) {
            Ok(self.bump().1)
        } else {
            self.err(format!("expected `{k}`, found {}", self.peek()))
        }
    }
    fn ident(&mut self) -> PResult<(String, Span)> {
        match self.peek().clone() {
            Tok::Ident(s) => {
                let sp = self.bump().1;
                Ok((s, sp))
            }
            t => self.err(format!("expected a name, found {t}")),
        }
    }
    fn string(&mut self) -> PResult<(String, Span)> {
        match self.peek().clone() {
            Tok::Str(s) => {
                let sp = self.bump().1;
                Ok((s, sp))
            }
            t => self.err(format!("expected a string, found {t}")),
        }
    }
    fn color(&mut self) -> PResult<String> {
        match self.peek().clone() {
            Tok::Color(c) => {
                self.bump();
                Ok(c)
            }
            t => self.err(format!("expected a colour like #C2C3C7, found {t}")),
        }
    }

    pub fn file(&mut self) -> PResult<Vec<Item>> {
        let mut items = Vec::new();
        while *self.peek() != Tok::Eof {
            let st = self.span().start;
            if self.eat_kw("import") {
                let (path, _) = self.string()?;
                let alias = if self.eat_kw("as") { Some(self.ident()?.0) } else { None };
                self.eat_sym(";");
                items.push(Item::Import { path, alias, span: Span { start: st, end: self.prev_end() } });
            } else if self.eat_kw("vehicle") {
                let (name, _) = self.string()?;
                self.expect_sym("{")?;
                let body = self.stmts()?;
                items.push(Item::Vehicle { name, body, span: Span { start: st, end: self.prev_end() } });
            } else if self.eat_kw("graph") {
                items.push(Item::Graph(Box::new(self.graph()?)));
            } else if self.eat_kw("microcontroller") {
                let (name, _) = self.string()?;
                self.expect_sym("(")?;
                let width = self.expr_bp(5)?;
                self.expect_kw("x")?;
                let length = self.expr_bp(5)?;
                self.expect_sym(")")?;
                self.expect_sym("{")?;
                let body = self.mc_stmts()?;
                items.push(Item::Mc { name, width, length, body, span: Span { start: st, end: self.prev_end() } });
            } else {
                return self.err(format!("expected `vehicle`, `graph`, `microcontroller` or `import`, found {}", self.peek()));
            }
        }
        Ok(items)
    }

    fn pattern(&mut self) -> PResult<Pattern> {
        if self.eat_sym("(") {
            let mut v = vec![self.pattern()?];
            while self.eat_sym(",") {
                v.push(self.pattern()?);
            }
            self.expect_sym(")")?;
            Ok(Pattern::Tuple(v))
        } else {
            let (n, sp) = self.ident()?;
            Ok(Pattern::Name(n, sp))
        }
    }

    fn target(&mut self) -> PResult<Target> {
        let (name, sp) = self.ident()?;
        let index = if self.eat_sym("[") {
            let e = self.expr()?;
            self.expect_sym("]")?;
            Some(e)
        } else {
            None
        };
        Ok(Target { name, index, span: Span { start: sp.start, end: self.prev_end() } })
    }

    fn orient(&mut self) -> PResult<Orient> {
        let mut o = Orient { facing: None, up: None, raw: None, default_rot: false };
        loop {
            if self.eat_kw("rot") {
                if self.eat_kw("default") {
                    o.default_rot = true;
                } else {
                    o.raw = Some(self.string()?);
                }
            } else if self.eat_kw("facing") {
                o.facing = Some(self.expr()?);
            } else if self.eat_kw("up") {
                o.up = Some(self.expr()?);
            } else {
                return Ok(o);
            }
        }
    }

    /// Is the upcoming statement `target = ...` (with an optional `[index]`)?
    fn at_assignment(&self) -> bool {
        if !matches!(self.peek(), Tok::Ident(_)) {
            return false;
        }
        let mut k = 1;
        if matches!(self.peek_at(1), Tok::Sym("[")) {
            let mut depth = 0;
            loop {
                match self.peek_at(k) {
                    Tok::Sym("[") => depth += 1,
                    Tok::Sym("]") => {
                        depth -= 1;
                        if depth == 0 {
                            k += 1;
                            break;
                        }
                    }
                    Tok::Eof => return false,
                    _ => {}
                }
                k += 1;
            }
        }
        matches!(self.peek_at(k), Tok::Sym("="))
    }

    fn stmts(&mut self) -> PResult<Vec<Stmt>> {
        let mut out = Vec::new();
        while !self.eat_sym("}") {
            if *self.peek() == Tok::Eof {
                return self.err("missing `}`");
            }
            out.push(self.stmt()?);
            self.eat_sym(";");
        }
        Ok(out)
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        let st = self.span();
        if self.is_kw("paint") && matches!(self.peek_at(1), Tok::Ident(x) if x == "default") {
            self.bump();
            self.bump();
            self.expect_sym("=")?;
            return Ok(Stmt::PaintDefault(self.color()?, st));
        }
        if self.is_kw("allow") && matches!(self.peek_at(1), Tok::Ident(_)) {
            self.bump();
            let (what, sp) = self.ident()?;
            return Ok(Stmt::Allow(what, sp));
        }
        if self.eat_kw("let") {
            let (n, _) = self.ident()?;
            self.expect_sym("=")?;
            return Ok(Stmt::Let(n, self.expr()?));
        }
        if self.eat_kw("for") {
            let pat = self.pattern()?;
            self.expect_kw("in")?;
            let iter = self.expr()?;
            self.expect_sym("{")?;
            let body = self.stmts()?;
            return Ok(Stmt::For { pat, iter, body });
        }
        if self.is_kw("child") && matches!(self.peek_at(1), Tok::Sym("{") | Tok::Ident(_)) {
            self.bump();
            let of = if self.eat_kw("of") { Some(self.expr()?) } else { None };
            let at = if self.eat_kw("at") { Some(self.expr()?) } else { None };
            let orient = self.orient()?;
            let paint = if self.eat_kw("paint") { Some(self.color()?) } else { None };
            let props = self.props_block()?;
            return Ok(Stmt::Child { of, at, orient, paint, props, span: st });
        }
        if self.is_kw("body") && matches!(self.peek_at(1), Tok::Sym("{")) {
            self.bump();
            self.bump();
            return Ok(Stmt::Body { body: self.stmts()? });
        }
        if self.is_kw("on") && !matches!(self.peek_at(1), Tok::Sym("=")) {
            self.bump();
            let mut targets = vec![self.expr()?];
            while self.eat_sym(",") {
                targets.push(self.expr()?);
            }
            self.expect_sym("{")?;
            let body = self.stmts()?;
            return Ok(Stmt::On { targets, body });
        }
        if self.is_kw("link") && matches!(self.peek_at(1), Tok::Ident(_)) {
            self.bump();
            let (ty, ty_span) = self.ident()?;
            let a = self.expr()?;
            let b = self.expr()?;
            return Ok(Stmt::Link { ty, ty_span, a, b });
        }
        if self.eat_kw("wire") {
            let from = self.expr()?;
            self.expect_sym("->")?;
            let to = self.expr()?;
            return Ok(Stmt::Wire { from, to, span: Span { start: st.start, end: self.prev_end() } });
        }
        if self.is_kw("loft") && matches!(self.peek_at(1), Tok::Ident(_)) {
            self.bump();
            if !self.eat_kw("along") {
                return self.err("expected `along x|y|z` after `loft`");
            }
            let (axis, axis_span) = self.ident()?;
            let (mut part, mut part_span, mut paint, mut hollow) = ("block".to_string(), axis_span, None, None);
            let mut skips = vec![];
            loop {
                if self.eat_kw("part") {
                    let (p, s) = self.ident()?;
                    part = p;
                    part_span = s;
                } else if self.eat_kw("paint") {
                    paint = Some(self.color()?);
                } else if self.eat_kw("hollow") {
                    hollow = Some(self.expr()?);
                } else if self.eat_kw("skip") {
                    self.expect_kw("from")?;
                    let a = self.expr()?;
                    self.expect_kw("to")?;
                    skips.push((a, self.expr()?));
                } else {
                    break;
                }
            }
            self.expect_sym("{")?;
            let mut sections = vec![];
            while !self.eat_sym("}") {
                if self.eat_kw("skip") {
                    self.expect_kw("from")?;
                    let a = self.expr()?;
                    self.expect_kw("to")?;
                    skips.push((a, self.expr()?));
                    continue;
                }
                if !self.eat_kw("at") {
                    return self.err("a loft section is `at <position> <shape>(...)`, or `skip from a to b`");
                }
                let pos = self.expr()?;
                let shape = self.expr()?;
                sections.push((pos, shape));
            }
            return Ok(Stmt::Loft { axis, axis_span, part, part_span, paint, hollow, skips, sections });
        }
        if self.eat_kw("fill") {
            let (part, part_span) = self.ident()?;
            self.expect_kw("from")?;
            let from = self.expr()?;
            self.expect_kw("to")?;
            let to = self.expr()?;
            let orient = self.orient()?;
            let paint = if self.eat_kw("paint") { Some(self.color()?) } else { None };
            return Ok(Stmt::Fill { part, part_span, from, to, orient, paint });
        }
        let target = if self.at_assignment() {
            let t = self.target()?;
            self.expect_sym("=")?;
            Some(t)
        } else {
            None
        };
        if self.is_kw("microcontroller") && matches!(self.peek_at(1), Tok::Ident(_)) {
            self.bump();
            let (mc, mc_span) = self.ident()?;
            self.expect_kw("at")?;
            let at = self.expr()?;
            let orient = self.orient()?;
            let paint = if self.eat_kw("paint") { Some(self.color()?) } else { None };
            let props = self.props_block()?;
            return Ok(Stmt::PlaceMc { target, mc, mc_span, at, orient, paint, props });
        }
        let (part, part_span) = self.ident()?;
        if !self.is_kw("at") {
            return self.err(format!("expected `at` after part `{part}`, found {}", self.peek()));
        }
        self.bump();
        let at = self.expr()?;
        let orient = self.orient()?;
        let paint = if self.eat_kw("paint") { Some(self.color()?) } else { None };
        let nochild = self.eat_kw("nochild");
        let props = self.props_block()?;
        Ok(Stmt::Place { target, part, part_span, at, orient, paint, props, nochild })
    }

    fn props_block(&mut self) -> PResult<Vec<(String, Span, Expr)>> {
        let mut props = Vec::new();
        if self.eat_sym("{") {
            while !self.eat_sym("}") {
                let (k, sp) = self.ident()?;
                self.expect_sym("=")?;
                props.push((k, sp, self.expr()?));
                self.eat_sym(",");
                self.eat_sym(";");
            }
        }
        Ok(props)
    }

    fn mc_stmts(&mut self) -> PResult<Vec<McStmt>> {
        let mut out = Vec::new();
        while !self.eat_sym("}") {
            if *self.peek() == Tok::Eof {
                return self.err("missing `}`");
            }
            out.push(self.mc_stmt()?);
            self.eat_sym(";");
        }
        Ok(out)
    }

    fn mc_stmt(&mut self) -> PResult<McStmt> {
        let st = self.span();
        if self.is_kw("in") || self.is_kw("out") {
            let input = self.is_kw("in");
            self.bump();
            let (ty, ty_span) = self.ident()?;
            let target = self.target()?;
            self.expect_kw("at")?;
            let at = self.expr()?;
            return Ok(McStmt::Port { input, ty, ty_span, target, at });
        }
        if self.eat_kw("property") {
            let (ty, _) = self.ident()?;
            let (name, span) = match self.peek().clone() {
                Tok::Str(s) => (s, self.bump().1),
                _ => self.ident()?,
            };
            self.expect_sym("=")?;
            let value = self.expr()?;
            let mut extra = Vec::new();
            if self.eat_sym("{") {
                while !self.eat_sym("}") {
                    let (k, _) = self.ident()?;
                    self.expect_sym("=")?;
                    extra.push((k, self.expr()?));
                    self.eat_sym(",");
                    self.eat_sym(";");
                }
            }
            return Ok(McStmt::Property { ty, name, span, value, extra });
        }
        if self.is_kw("script") && matches!(self.peek_at(1), Tok::Sym("=")) {
            self.bump();
            self.bump();
            self.expect_kw("lua")?;
            let code = if self.eat_kw("file") {
                let (p, sp) = self.string()?;
                ScriptCode::File(p, sp)
            } else {
                ScriptCode::Inline(self.string()?.0)
            };
            let mut inputs = Vec::new();
            if self.eat_sym("{") {
                while !self.eat_sym("}") {
                    self.expect_kw("input")?;
                    let (n, sp) = self.ident()?;
                    let ch = if self.eat_sym("->") { Some(self.expr()?) } else { None };
                    inputs.push((n, sp, ch));
                    self.eat_sym(",");
                    self.eat_sym(";");
                }
            }
            return Ok(McStmt::Script { code, inputs, span: Span { start: st.start, end: self.prev_end() } });
        }
        if self.eat_kw("let") {
            let (n, _) = self.ident()?;
            self.expect_sym("=")?;
            return Ok(McStmt::Let(n, self.expr()?));
        }
        if self.eat_kw("for") {
            let pat = self.pattern()?;
            self.expect_kw("in")?;
            let iter = self.expr()?;
            self.expect_sym("{")?;
            let body = self.mc_stmts()?;
            return Ok(McStmt::For { pat, iter, body });
        }
        let target = self.target()?;
        self.expect_sym("=")?;
        Ok(McStmt::Assign { target, value: self.expr()? })
    }

    // Pratt parser. Binding powers: || 1, && 2, comparisons 3, .. 4, + - 5, * / % 6, ^ 7, unary 8.
    pub fn expr(&mut self) -> PResult<Expr> {
        self.expr_bp(0)
    }

    fn expr_bp(&mut self, min: u8) -> PResult<Expr> {
        let mut lhs = self.prefix()?;
        loop {
            let (op, bp, right_assoc): (&'static str, u8, bool) = match self.peek() {
                Tok::Sym(s) => match *s {
                    "||" => ("||", 1, false),
                    "&&" => ("&&", 2, false),
                    "==" | "!=" | "<" | ">" | "<=" | ">=" => (s, 3, false),
                    ".." => ("..", 4, false),
                    "+" | "-" => (s, 5, false),
                    "*" | "/" | "%" => (s, 6, false),
                    "^" => ("^", 7, true),
                    _ => break,
                },
                _ => break,
            };
            if bp < min || (bp == min && !right_assoc) {
                break;
            }
            self.bump();
            let rhs = self.expr_bp(if right_assoc { bp } else { bp + 1 })?;
            let span = Span { start: lhs.span.start, end: rhs.span.end };
            lhs = if op == ".." {
                Expr { kind: ExprKind::Range(Box::new(lhs), Box::new(rhs)), span }
            } else {
                Expr { kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span }
            };
        }
        Ok(lhs)
    }

    fn prefix(&mut self) -> PResult<Expr> {
        let (t, sp) = self.bump();
        let mut e = match t {
            Tok::Num(n) => Expr { kind: ExprKind::Num(n), span: sp },
            Tok::Str(s) => Expr { kind: ExprKind::Str(s), span: sp },
            Tok::Color(c) => Expr { kind: ExprKind::Color(c), span: sp },
            Tok::Sym("-") | Tok::Sym("+") | Tok::Sym("!") => {
                let op = if let Tok::Sym(s) = t { s } else { unreachable!() };
                let inner = self.expr_bp(8)?;
                let span = Span { start: sp.start, end: inner.span.end };
                Expr { kind: ExprKind::Unary(op, Box::new(inner)), span }
            }
            Tok::Sym("(") => {
                let mut items = vec![self.expr()?];
                let mut comma = false;
                while self.eat_sym(",") {
                    comma = true;
                    if self.is_sym(")") {
                        break;
                    }
                    items.push(self.expr()?);
                }
                self.expect_sym(")")?;
                let span = Span { start: sp.start, end: self.prev_end() };
                if items.len() == 1 && !comma {
                    let mut e = items.pop().unwrap();
                    e.span = span;
                    e
                } else {
                    Expr { kind: ExprKind::Tuple(items), span }
                }
            }
            Tok::Sym("[") => {
                let mut items = Vec::new();
                while !self.eat_sym("]") {
                    items.push(self.expr()?);
                    if !self.eat_sym(",") {
                        self.expect_sym("]")?;
                        break;
                    }
                }
                Expr { kind: ExprKind::List(items), span: Span { start: sp.start, end: self.prev_end() } }
            }
            Tok::Ident(name) => {
                if self.is_sym("(") {
                    self.bump();
                    let mut args = Vec::new();
                    while !self.eat_sym(")") {
                        args.push(self.expr()?);
                        if !self.eat_sym(",") {
                            self.expect_sym(")")?;
                            break;
                        }
                    }
                    Expr { kind: ExprKind::Call(name, args), span: Span { start: sp.start, end: self.prev_end() } }
                } else {
                    Expr { kind: ExprKind::Ident(name), span: sp }
                }
            }
            t => return Err(Diag::new(&self.src, sp, format!("expected an expression, found {t}"))),
        };
        // Postfix: indexing and fields.
        loop {
            if self.is_sym("[") {
                self.bump();
                let idx = self.expr()?;
                self.expect_sym("]")?;
                let span = Span { start: e.span.start, end: self.prev_end() };
                e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(idx)), span };
            } else if self.is_sym(".") && matches!(self.peek_at(1), Tok::Ident(_)) {
                self.bump();
                let (f, _) = self.ident()?;
                let span = Span { start: e.span.start, end: self.prev_end() };
                e = Expr { kind: ExprKind::Field(Box::new(e), f), span };
            } else {
                return Ok(e);
            }
        }
    }
}

pub fn parse(src: Rc<Source>) -> PResult<Vec<Item>> {
    Parser::new(src)?.file()
}

pub mod graph;
