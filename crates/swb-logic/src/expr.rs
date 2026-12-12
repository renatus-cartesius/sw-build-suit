//! Function-block expressions (`e` attribute): `clamp(x*0.14,0,1)`, `(x&!y)|(!x&y)`.
//!
//! Variables x, y, z, w, a, b, c, d are inputs 1–8. Number expressions use + - * / % ^ and the
//! usual functions; boolean expressions use & | ! and ^ (xor). Parsed once, evaluated per tick.

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Var(usize),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Cmp(&'static str, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

#[derive(Debug, Clone, Copy)]
pub enum Func {
    Abs, Acos, Asin, Atan, Atan2, Ceil, Clamp, Cos, Exp, Floor, Lerp, Log, Max, Min, Pow, Round, Sgn, Sin, Sqrt, Tan,
}

const VARS: [&str; 8] = ["x", "y", "z", "w", "a", "b", "c", "d"];

#[derive(Debug, thiserror::Error)]
#[error("bad expression `{text}`: {msg}")]
pub struct ExprError {
    pub text: String,
    pub msg: String,
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
    boolean: bool,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn eat2(&mut self, a: &str) -> bool {
        self.ws();
        if self.s[self.i..].starts_with(a.as_bytes()) {
            self.i += a.len();
            true
        } else {
            false
        }
    }

    // Precedence: | (1) ; & (2) ; comparisons (3) ; + - (4) ; * / % (5) ; ^ (6, right) ; unary.
    fn expr(&mut self, min: u8) -> Result<Expr, String> {
        let mut lhs = self.unary()?;
        loop {
            let (op, bp): (&str, u8) = match self.peek() {
                Some(b'|') => ("|", 1),
                Some(b'&') => ("&", 2),
                Some(b'<') | Some(b'>') | Some(b'=') | Some(b'!') if self.cmp_ahead() => ("cmp", 3),
                Some(b'+') => ("+", 4),
                Some(b'-') => ("-", 4),
                Some(b'*') => ("*", 5),
                Some(b'/') => ("/", 5),
                Some(b'%') => ("%", 5),
                Some(b'^') => ("^", 6),
                _ => break,
            };
            if bp < min {
                break;
            }
            if op == "cmp" {
                let c = ["<=", ">=", "==", "!=", "<", ">"].into_iter().find(|c| self.eat2(c)).unwrap();
                let rhs = self.expr(bp + 1)?;
                lhs = Expr::Cmp(c, Box::new(lhs), Box::new(rhs));
                continue;
            }
            self.i += 1;
            let next = if op == "^" && !self.boolean { bp } else { bp + 1 };
            let rhs = self.expr(next)?;
            lhs = Expr::Bin(op.chars().next().unwrap(), Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn cmp_ahead(&mut self) -> bool {
        let r = &self.s[self.i..];
        r.starts_with(b"<") || r.starts_with(b">") || r.starts_with(b"==") || r.starts_with(b"!=")
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(b'-') {
            return Ok(Expr::Neg(Box::new(self.expr(6)?)));
        }
        if self.eat(b'+') {
            return self.expr(6);
        }
        if self.peek() == Some(b'!') && !self.s[self.i..].starts_with(b"!=") {
            self.i += 1;
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(b'(') => {
                self.i += 1;
                let e = self.expr(0)?;
                if !self.eat(b')') {
                    return Err("missing `)`".into());
                }
                Ok(e)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let st = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
                    self.i += 1;
                }
                if self.i < self.s.len() && (self.s[self.i] == b'e' || self.s[self.i] == b'E') {
                    let save = self.i;
                    self.i += 1;
                    if self.i < self.s.len() && (self.s[self.i] == b'-' || self.s[self.i] == b'+') {
                        self.i += 1;
                    }
                    if self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                            self.i += 1;
                        }
                    } else {
                        self.i = save;
                    }
                }
                let t = std::str::from_utf8(&self.s[st..self.i]).unwrap();
                t.parse().map(Expr::Num).map_err(|_| format!("bad number `{t}`"))
            }
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let st = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
                    self.i += 1;
                }
                let name = std::str::from_utf8(&self.s[st..self.i]).unwrap().to_ascii_lowercase();
                if self.eat(b'(') {
                    let mut args = vec![];
                    if !self.eat(b')') {
                        loop {
                            args.push(self.expr(0)?);
                            if self.eat(b')') {
                                break;
                            }
                            if !self.eat(b',') {
                                return Err("expected `,` or `)`".into());
                            }
                        }
                    }
                    use Func::*;
                    let (f, n) = match name.as_str() {
                        "abs" => (Abs, 1),
                        "acos" => (Acos, 1),
                        "asin" => (Asin, 1),
                        "atan" if args.len() == 2 => (Atan2, 2),
                        "atan" => (Atan, 1),
                        "atan2" => (Atan2, 2),
                        "ceil" => (Ceil, 1),
                        "clamp" => (Clamp, 3),
                        "cos" => (Cos, 1),
                        "exp" => (Exp, 1),
                        "floor" => (Floor, 1),
                        "lerp" => (Lerp, 3),
                        "log" => (Log, 1),
                        "max" => (Max, 2),
                        "min" => (Min, 2),
                        "pow" => (Pow, 2),
                        "round" if args.len() == 2 => (Round, 2),
                        "round" => (Round, 1),
                        "sgn" | "sign" => (Sgn, 1),
                        "sin" => (Sin, 1),
                        "sqrt" => (Sqrt, 1),
                        "tan" => (Tan, 1),
                        _ => return Err(format!("unknown function `{name}`")),
                    };
                    if args.len() != n {
                        return Err(format!("`{name}` takes {n} arguments"));
                    }
                    return Ok(Expr::Call(f, args));
                }
                if name == "pi" {
                    return Ok(Expr::Num(std::f64::consts::PI));
                }
                match VARS.iter().position(|v| *v == name) {
                    Some(i) => Ok(Expr::Var(i)),
                    None => Err(format!("unknown name `{name}`")),
                }
            }
            Some(c) => Err(format!("unexpected `{}`", c as char)),
            None => Err("unexpected end".into()),
        }
    }
}

pub fn parse(text: &str, boolean: bool) -> Result<Expr, ExprError> {
    let mut p = P { s: text.as_bytes(), i: 0, boolean };
    let e = if text.trim().is_empty() { Ok(Expr::Num(0.0)) } else { p.expr(0) };
    let e = e.map_err(|msg| ExprError { text: text.into(), msg })?;
    if p.peek().is_some() {
        return Err(ExprError { text: text.into(), msg: format!("unexpected `{}`", p.s[p.i] as char) });
    }
    Ok(e)
}

impl Expr {
    /// Numeric evaluation (bools are 1/0).
    pub fn eval(&self, v: &[f32; 8]) -> f32 {
        self.eval64(v) as f32
    }

    fn eval64(&self, v: &[f32; 8]) -> f64 {
        use Func::*;
        match self {
            Expr::Num(n) => *n,
            Expr::Var(i) => v[*i] as f64,
            Expr::Neg(e) => -e.eval64(v),
            Expr::Not(e) => (e.eval64(v) == 0.0) as i32 as f64,
            Expr::Bin(op, a, b) => {
                let (x, y) = (a.eval64(v), b.eval64(v));
                match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    '/' => x / y,
                    '%' => x % y,
                    '^' => x.powf(y),
                    '&' => (x != 0.0 && y != 0.0) as i32 as f64,
                    '|' => (x != 0.0 || y != 0.0) as i32 as f64,
                    _ => 0.0,
                }
            }
            Expr::Cmp(op, a, b) => {
                let (x, y) = (a.eval64(v), b.eval64(v));
                (match *op {
                    "<" => x < y,
                    ">" => x > y,
                    "<=" => x <= y,
                    ">=" => x >= y,
                    "==" => x == y,
                    _ => x != y,
                }) as i32 as f64
            }
            Expr::Call(f, args) => {
                let a = |i: usize| args[i].eval64(v);
                match f {
                    Abs => a(0).abs(),
                    Acos => a(0).acos(),
                    Asin => a(0).asin(),
                    Atan => a(0).atan(),
                    Atan2 => a(0).atan2(a(1)),
                    Ceil => a(0).ceil(),
                    Clamp => a(0).max(a(1)).min(a(2)),
                    Cos => a(0).cos(),
                    Exp => a(0).exp(),
                    Floor => a(0).floor(),
                    Lerp => a(0) + (a(1) - a(0)) * a(2),
                    Log => a(0).ln(),
                    Max => a(0).max(a(1)),
                    Min => a(0).min(a(1)),
                    Pow => a(0).powf(a(1)),
                    // round(x, n): n decimal places (the game's files use `round (x, 1)`; semantics guessed).
                    Round if args.len() == 2 => {
                        let k = 10f64.powi(a(1) as i32);
                        (a(0) * k).round() / k
                    }
                    Round => a(0).round(),
                    Sgn => {
                        let x = a(0);
                        if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }
                    }
                    Sin => a(0).sin(),
                    Sqrt => a(0).sqrt(),
                    Tan => a(0).tan(),
                }
            }
        }
    }

    /// Boolean evaluation: `^` is xor.
    pub fn eval_bool(&self, v: &[bool; 8]) -> bool {
        match self {
            Expr::Num(n) => *n != 0.0,
            Expr::Var(i) => v[*i],
            Expr::Not(e) | Expr::Neg(e) => !e.eval_bool(v),
            Expr::Bin(op, a, b) => {
                let (x, y) = (a.eval_bool(v), b.eval_bool(v));
                match op {
                    '&' | '*' => x && y,
                    '|' | '+' => x || y,
                    '^' => x ^ y,
                    _ => false,
                }
            }
            Expr::Cmp(op, a, b) => {
                let (x, y) = (a.eval_bool(v), b.eval_bool(v));
                if *op == "==" { x == y } else { x != y }
            }
            Expr::Call(..) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        let v = [2.0, 3.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(parse("clamp((x*0.14),0,1)", false).unwrap().eval(&v), 0.28);
        assert_eq!(parse("lerp(y,z,x)*1.06", false).unwrap().eval(&[0.5, 2.0, 4.0, 0., 0., 0., 0., 0.]), 3.18);
        assert_eq!(parse("x^y^z", false).unwrap().eval(&v), 2f64.powf(3f64.powf(0.5)) as f32);
        assert_eq!(parse("-x^2", false).unwrap().eval(&v), -4.0);
        assert_eq!(parse("x*60*60", false).unwrap().eval(&v), 7200.0);
        assert_eq!(parse("x>y", false).unwrap().eval(&v), 0.0);
        assert_eq!(parse("2e-1+pi*0", false).unwrap().eval(&v), 0.2);
    }
    #[test]
    fn booleans() {
        let e = parse("(x&!y)|(!x&y)", true).unwrap();
        assert!(e.eval_bool(&[true, false, false, false, false, false, false, false]));
        assert!(!e.eval_bool(&[true, true, false, false, false, false, false, false]));
        assert!(parse("x^y", true).unwrap().eval_bool(&[true, false, false, false, false, false, false, false]));
        assert!(parse("x|y|z|w|a|b|c|d", true).unwrap().eval_bool(&[false, false, false, false, false, false, false, true]));
    }
}
