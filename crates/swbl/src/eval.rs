//! Compile-time values and evaluation of constant expressions.

use crate::syntax::*;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    Vec3([f64; 3]),
    Tuple(Vec<Value>),
    List(Vec<Value>),
    Str(String),
    Color(String),
    Bool(bool),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Num(n) => write!(f, "{}", swb_vehicle::fmt_f(*n)),
            Value::Vec3(v) => {
                // Unit axes print as +x, -z…; other vectors as (x, y, z).
                let names = ["x", "y", "z"];
                let nz: Vec<usize> = (0..3).filter(|&i| v[i] != 0.0).collect();
                if nz.len() == 1 && v[nz[0]].abs() == 1.0 {
                    write!(f, "{}{}", if v[nz[0]] > 0.0 { "+" } else { "-" }, names[nz[0]])
                } else {
                    write!(f, "({}, {}, {})", swb_vehicle::fmt_f(v[0]), swb_vehicle::fmt_f(v[1]), swb_vehicle::fmt_f(v[2]))
                }
            }
            Value::Tuple(v) => write!(f, "({})", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")),
            Value::List(v) => write!(f, "[{}]", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")),
            Value::Str(s) => write!(f, "{s}"),
            Value::Color(c) => write!(f, "#{c}"),
            Value::Bool(b) => write!(f, "{b}"),
        }
    }
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Num(_) => "number",
            Value::Vec3(_) => "vector",
            Value::Tuple(_) => "tuple",
            Value::List(_) => "list",
            Value::Str(_) => "string",
            Value::Color(_) => "colour",
            Value::Bool(_) => "bool",
        }
    }

    /// Index key text used for `name[key]` maps of components and ports.
    pub fn key(&self) -> String {
        self.to_string()
    }
}

/// Lexically scoped variables.
#[derive(Default)]
pub struct Env {
    scopes: Vec<HashMap<String, Value>>,
}

impl Env {
    pub fn new() -> Self {
        let mut g = HashMap::new();
        g.insert("x".into(), Value::Vec3([1.0, 0.0, 0.0]));
        g.insert("y".into(), Value::Vec3([0.0, 1.0, 0.0]));
        g.insert("z".into(), Value::Vec3([0.0, 0.0, 1.0]));
        g.insert("pi".into(), Value::Num(std::f64::consts::PI));
        g.insert("true".into(), Value::Bool(true));
        g.insert("false".into(), Value::Bool(false));
        Env { scopes: vec![g] }
    }
    pub fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }
    pub fn pop(&mut self) {
        self.scopes.pop();
    }
    pub fn set(&mut self, k: &str, v: Value) {
        self.scopes.last_mut().unwrap().insert(k.into(), v);
    }
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.scopes.iter().rev().find_map(|s| s.get(k))
    }

    pub fn bind(&mut self, src: &Rc<Source>, pat: &Pattern, v: Value, span: Span) -> PResult<()> {
        match pat {
            Pattern::Name(n, _) => {
                self.set(n, v);
                Ok(())
            }
            Pattern::Tuple(ps) => {
                let items = match v {
                    Value::Tuple(t) | Value::List(t) => t,
                    Value::Vec3(a) => a.iter().map(|x| Value::Num(*x)).collect(),
                    other => return Err(Diag::new(src, span, format!("cannot unpack a {} into a tuple pattern", other.type_name()))),
                };
                if items.len() != ps.len() {
                    return Err(Diag::new(src, span, format!("pattern has {} parts, value has {}", ps.len(), items.len())));
                }
                for (p, x) in ps.iter().zip(items) {
                    self.bind(src, p, x, span)?;
                }
                Ok(())
            }
        }
    }
}

fn num_tuple_to_vec(items: &[Value]) -> Option<Value> {
    if items.len() != 3 {
        return None;
    }
    let mut v = [0.0; 3];
    for (i, x) in items.iter().enumerate() {
        match x {
            Value::Num(n) => v[i] = *n,
            _ => return None,
        }
    }
    Some(Value::Vec3(v))
}

pub fn eval(src: &Rc<Source>, env: &Env, e: &Expr) -> PResult<Value> {
    let err = |msg: String| Diag::new(src, e.span, msg);
    Ok(match &e.kind {
        ExprKind::Num(n) => Value::Num(*n),
        ExprKind::Str(s) => Value::Str(s.clone()),
        ExprKind::Color(c) => Value::Color(c.clone()),
        ExprKind::Ident(n) => env.get(n).cloned().ok_or_else(|| err(format!("unknown name `{n}`")))?,
        ExprKind::Tuple(items) => {
            let vs = items.iter().map(|x| eval(src, env, x)).collect::<PResult<Vec<_>>>()?;
            num_tuple_to_vec(&vs).unwrap_or(Value::Tuple(vs))
        }
        ExprKind::List(items) => Value::List(items.iter().map(|x| eval(src, env, x)).collect::<PResult<_>>()?),
        ExprKind::Range(a, b) => {
            let (a, b) = (num(src, env, a)?, num(src, env, b)?);
            if a.fract() != 0.0 || b.fract() != 0.0 {
                return Err(err("range bounds must be whole numbers".into()));
            }
            let (a, b) = (a as i64, b as i64);
            let v: Vec<Value> = if a <= b { (a..=b).map(|i| Value::Num(i as f64)).collect() } else { (b..=a).rev().map(|i| Value::Num(i as f64)).collect() };
            Value::List(v)
        }
        ExprKind::Unary(op, x) => {
            let v = eval(src, env, x)?;
            match (*op, v) {
                ("+", v @ (Value::Num(_) | Value::Vec3(_))) => v,
                ("-", Value::Num(n)) => Value::Num(-n),
                ("-", Value::Vec3(a)) => Value::Vec3(a.map(|x| -x)),
                ("!", Value::Bool(b)) => Value::Bool(!b),
                (op, v) => return Err(err(format!("cannot apply `{op}` to a {}", v.type_name()))),
            }
        }
        ExprKind::Binary(op, a, b) => {
            let (va, vb) = (eval(src, env, a)?, eval(src, env, b)?);
            binary(op, va, vb).map_err(err)?
        }
        ExprKind::Index(base, idx) => {
            let b = eval(src, env, base)?;
            let i = num(src, env, idx)?;
            let items = match b {
                Value::List(v) | Value::Tuple(v) => v,
                Value::Vec3(a) => a.iter().map(|x| Value::Num(*x)).collect(),
                other => return Err(err(format!("cannot index a {}", other.type_name()))),
            };
            // Lists are indexed from 1, like Lua and the game's channels.
            let k = i as i64 - 1;
            items.get(k as usize).filter(|_| k >= 0).cloned().ok_or_else(|| err(format!("index {i} out of range 1..{}", items.len())))?
        }
        ExprKind::Field(base, f) => {
            let b = eval(src, env, base)?;
            match (b, f.as_str()) {
                (Value::Vec3(a), "x") => Value::Num(a[0]),
                (Value::Vec3(a), "y") => Value::Num(a[1]),
                (Value::Vec3(a), "z") => Value::Num(a[2]),
                (v, f) => return Err(err(format!("a {} has no field `{f}`", v.type_name()))),
            }
        }
        ExprKind::Call(name, args) => {
            let vs = args.iter().map(|x| eval(src, env, x)).collect::<PResult<Vec<_>>>()?;
            call(name, &vs).map_err(err)?
        }
    })
}

pub fn num(src: &Rc<Source>, env: &Env, e: &Expr) -> PResult<f64> {
    match eval(src, env, e)? {
        Value::Num(n) => Ok(n),
        v => Err(Diag::new(src, e.span, format!("expected a number, found a {} ({v})", v.type_name()))),
    }
}

/// A whole-voxel vector.
pub fn ivec(src: &Rc<Source>, env: &Env, e: &Expr) -> PResult<[i32; 3]> {
    match eval(src, env, e)? {
        Value::Vec3(v) => {
            if v.iter().any(|x| x.fract() != 0.0) {
                return Err(Diag::new(src, e.span, format!("position {} is not on the voxel grid", Value::Vec3(v))));
            }
            Ok(v.map(|x| x as i32))
        }
        v => Err(Diag::new(src, e.span, format!("expected a vector like (x, y, z) or +x, found a {}", v.type_name()))),
    }
}

fn binary(op: &str, a: Value, b: Value) -> Result<Value, String> {
    use Value::*;
    let cmp = |x: f64, y: f64| -> Option<bool> {
        Some(match op {
            "==" => x == y,
            "!=" => x != y,
            "<" => x < y,
            ">" => x > y,
            "<=" => x <= y,
            ">=" => x >= y,
            _ => return None,
        })
    };
    Ok(match (a, b) {
        (Num(x), Num(y)) => match op {
            "+" => Num(x + y),
            "-" => Num(x - y),
            "*" => Num(x * y),
            "/" => Num(x / y),
            "%" => Num(x.rem_euclid(y)),
            "^" => Num(x.powf(y)),
            _ => Bool(cmp(x, y).ok_or(format!("`{op}` needs bools"))?),
        },
        (Vec3(x), Vec3(y)) => match op {
            "+" => Vec3([x[0] + y[0], x[1] + y[1], x[2] + y[2]]),
            "-" => Vec3([x[0] - y[0], x[1] - y[1], x[2] - y[2]]),
            "==" => Bool(x == y),
            "!=" => Bool(x != y),
            _ => return Err(format!("cannot apply `{op}` to two vectors")),
        },
        (Vec3(x), Num(k)) => match op {
            "*" => Vec3(x.map(|v| v * k)),
            "/" => Vec3(x.map(|v| v / k)),
            _ => return Err(format!("cannot apply `{op}` to a vector and a number")),
        },
        (Num(k), Vec3(x)) if op == "*" => Vec3(x.map(|v| v * k)),
        (Bool(x), Bool(y)) => match op {
            "&&" => Bool(x && y),
            "||" => Bool(x || y),
            "==" => Bool(x == y),
            "!=" => Bool(x != y),
            _ => return Err(format!("cannot apply `{op}` to bools")),
        },
        (Str(x), Str(y)) if op == "+" => Str(x + &y),
        (Str(x), y) if op == "+" => Str(x + &y.to_string()),
        (a, b) => return Err(format!("cannot apply `{op}` to a {} and a {}", a.type_name(), b.type_name())),
    })
}

fn call(name: &str, a: &[Value]) -> Result<Value, String> {
    let n = |i: usize| match a.get(i) {
        Some(Value::Num(x)) => Ok(*x),
        Some(v) => Err(format!("`{name}` argument {} must be a number, not a {}", i + 1, v.type_name())),
        None => Err(format!("`{name}` needs {} arguments", i + 1)),
    };
    Ok(Value::Num(match name {
        "abs" => n(0)?.abs(),
        "floor" => n(0)?.floor(),
        "ceil" => n(0)?.ceil(),
        "round" => n(0)?.round(),
        "sqrt" => n(0)?.sqrt(),
        "sin" => n(0)?.sin(),
        "cos" => n(0)?.cos(),
        "tan" => n(0)?.tan(),
        "min" => n(0)?.min(n(1)?),
        "max" => n(0)?.max(n(1)?),
        "clamp" => n(0)?.clamp(n(1)?, n(2)?),
        "lerp" => n(0)? + (n(1)? - n(0)?) * n(2)?,
        "len" => match a.first() {
            Some(Value::List(v) | Value::Tuple(v)) => v.len() as f64,
            Some(Value::Str(s)) => s.chars().count() as f64,
            _ => return Err("`len` takes a list or string".into()),
        },
        "str" => return Ok(Value::Str(a.iter().map(|v| v.to_string()).collect())),
        _ => return Err(format!("unknown function `{name}`")),
    }))
}
