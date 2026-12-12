//! Compiles `microcontroller` items into `swb_vehicle::Microcontroller`.
//!
//! Component type ids used here (inferred from the game's own saved microcontrollers; see
//! `docs/mc-components.md`): 2/3 number in/out bridge, 0/1 bool, 4/5 composite,
//! 10 function (3 inputs), 36 function (8 inputs), 45 function (1 input),
//! 29 composite read bool, 31 composite read number, 33 property toggle, 34 property number,
//! 40 composite write number, 41 composite write bool, 56 Lua script.

use crate::compile::node_key;
use crate::eval::*;
use crate::syntax::*;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use swb_catalog::NodeType;
use swb_vehicle::mc::bridge_type;
use swb_vehicle::{McComp, McNode, Microcontroller};

pub const T_FUNC1: i64 = 45;
pub const T_FUNC3: i64 = 10;
pub const T_FUNC8: i64 = 36;
pub const T_READ_BOOL: i64 = 29;
pub const T_READ_NUM: i64 = 31;
pub const T_PROP_TOGGLE: i64 = 33;
pub const T_PROP_NUM: i64 = 34;
pub const T_WRITE_NUM: i64 = 40;
pub const T_WRITE_BOOL: i64 = 41;
pub const T_LUA: i64 = 56;

const VARS: [&str; 8] = ["x", "y", "z", "w", "a", "b", "c", "d"];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Sig {
    comp: i64,
    node: i64,
    ty: NodeType,
}

struct Port {
    ty: NodeType,
    input: bool,
    bridge: i64,
    assigned: bool,
    span: Span,
}

pub struct McCompiler<'a> {
    src: Rc<Source>,
    dir: &'a Path,
    files: &'a crate::Tracker<'a>,
    env: Env,
    mc: Microcontroller,
    next_id: i64,
    next_node: i64,
    ports: HashMap<String, Port>,
    port_order: Vec<String>,
    props: HashMap<String, Sig>,
    script: Option<i64>,
    script_reads: HashMap<(bool, i64), i64>,
    columns: HashMap<i32, f64>,
}

fn port_type(src: &Rc<Source>, t: &str, sp: Span) -> PResult<NodeType> {
    Ok(match t {
        "bool" | "on_off" => NodeType::Bool,
        "number" => NodeType::Number,
        "composite" => NodeType::Composite,
        "video" => NodeType::Video,
        "audio" => NodeType::Audio,
        _ => return Err(Diag::new(src, sp, format!("unknown port type `{t}` (bool, number, composite, video, audio)"))),
    })
}

impl<'a> McCompiler<'a> {
    pub(crate) fn new(src: Rc<Source>, dir: &'a Path, files: &'a crate::Tracker<'a>, name: &str, width: i32, length: i32) -> Self {
        McCompiler {
            src,
            dir,
            files,
            env: Env::new(),
            mc: Microcontroller::new(name, width, length),
            next_id: 1,
            next_node: 1,
            ports: HashMap::new(),
            port_order: vec![],
            props: HashMap::new(),
            script: None,
            script_reads: HashMap::new(),
            columns: HashMap::new(),
        }
    }

    fn err<T>(&self, span: Span, msg: impl Into<String>) -> PResult<T> {
        Err(Diag::new(&self.src, span, msg))
    }

    /// Editor-grid position: one column per stage, stacked downwards.
    fn slot(&mut self, col: i32) -> [f64; 2] {
        let y = self.columns.entry(col).or_insert(0.0);
        let p = [col as f64 * 2.0, -*y];
        *y += 0.75;
        p
    }

    fn add(&mut self, ty: i64, col: i32) -> &mut McComp {
        let id = self.next_id;
        self.next_id += 1;
        let pos = self.slot(col);
        self.mc.components.push(McComp::new(ty, id, pos));
        self.mc.components.last_mut().unwrap()
    }

    fn comp_mut(&mut self, id: i64) -> &mut McComp {
        self.mc.components.iter_mut().chain(self.mc.bridges.iter_mut()).find(|c| c.id() == id).expect("component id")
    }

    pub fn compile(mut self, body: &[McStmt]) -> PResult<Microcontroller> {
        // Ports and the script first, so assignments may refer to any of them.
        self.declare(body)?;
        self.assign(body)?;
        for name in &self.port_order {
            let p = &self.ports[name];
            if !p.input && !p.assigned {
                return self.err(p.span, format!("output `{name}` is never assigned"));
            }
        }
        let max_id = self.next_id - 1;
        let max_node = self.next_node - 1;
        self.mc.attrs.push(("id_counter".into(), max_id.to_string()));
        self.mc.attrs.push(("id_counter_node".into(), max_node.to_string()));
        Ok(self.mc)
    }

    fn port_name(&self, t: &Target) -> PResult<String> {
        Ok(match &t.index {
            None => t.name.clone(),
            Some(e) => format!("{}{}", t.name, eval(&self.src, &self.env, e)?.key()),
        })
    }

    fn declare(&mut self, body: &[McStmt]) -> PResult<()> {
        for s in body {
            match s {
                McStmt::Let(n, e) => {
                    let v = eval(&self.src, &self.env, e)?;
                    self.env.set(n, v);
                }
                McStmt::For { pat, iter, body } => {
                    for it in self.items(iter)? {
                        self.env.push();
                        self.env.bind(&self.src, pat, it, iter.span)?;
                        let r = self.declare(body);
                        self.env.pop();
                        r?;
                    }
                }
                McStmt::Port { input, ty, ty_span, target, at } => {
                    let ty = port_type(&self.src, ty, *ty_span)?;
                    let name = self.port_name(target)?;
                    if self.ports.contains_key(&name) {
                        return self.err(target.span, format!("port `{name}` is already declared"));
                    }
                    let pos = match eval(&self.src, &self.env, at)? {
                        Value::Tuple(v) if v.len() == 2 => match (&v[0], &v[1]) {
                            (Value::Num(a), Value::Num(b)) => [*a as i32, *b as i32],
                            _ => return self.err(at.span, "port position is (x, z)"),
                        },
                        _ => return self.err(at.span, "port position is (x, z)"),
                    };
                    if pos[0] < 0 || pos[1] < 0 || pos[0] >= self.mc.width || pos[1] >= self.mc.length {
                        return self.err(at.span, format!("({}, {}) is outside the {}x{} chip", pos[0], pos[1], self.mc.width, self.mc.length));
                    }
                    if let Some(other) = self.mc.nodes.iter().find(|n| n.pos == pos) {
                        return self.err(at.span, format!("`{}` is already at ({}, {})", other.label, pos[0], pos[1]));
                    }
                    let bt = bridge_type(ty, *input).expect("signal type");
                    let id = self.next_id;
                    self.next_id += 1;
                    let col = if *input { -3 } else { 3 };
                    let p = self.slot(col);
                    self.mc.bridges.push(McComp::new(bt, id, p));
                    self.mc.nodes.push(McNode {
                        id: self.next_node,
                        component_id: id,
                        label: name.clone(),
                        input: *input,
                        ty,
                        description: String::new(),
                        pos,
                    });
                    self.next_node += 1;
                    self.ports.insert(name.clone(), Port { ty, input: *input, bridge: id, assigned: false, span: target.span });
                    self.port_order.push(name);
                }
                McStmt::Property { ty, name, span, value, extra } => {
                    let v = eval(&self.src, &self.env, value)?;
                    let key = node_key(name);
                    let sig = match ty.as_str() {
                        "number" => {
                            let Value::Num(n) = v else { return self.err(value.span, "a number property needs a number") };
                            let c = self.add(T_PROP_NUM, -2);
                            c.object.set_attr("n", name);
                            c.set_value("v", &swb_vehicle::fmt_f(n));
                            Sig { comp: c.id(), node: 0, ty: NodeType::Number }
                        }
                        "bool" | "toggle" => {
                            let Value::Bool(b) = v else { return self.err(value.span, "a bool property needs true or false") };
                            let mut on = "On".to_string();
                            let mut off = "Off".to_string();
                            for (k, e) in extra {
                                let s = eval(&self.src, &self.env, e)?.to_string();
                                match k.as_str() {
                                    "on" => on = s,
                                    "off" => off = s,
                                    _ => return self.err(e.span, format!("unknown toggle setting `{k}` (on, off)")),
                                }
                            }
                            let c = self.add(T_PROP_TOGGLE, -2);
                            c.object.set_attr("n", name);
                            c.object.set_attr("on", on);
                            c.object.set_attr("off", off);
                            if b {
                                c.object.set_attr("v", "true");
                            }
                            Sig { comp: c.id(), node: 0, ty: NodeType::Bool }
                        }
                        _ => return self.err(*span, format!("unknown property type `{ty}` (number, bool)")),
                    };
                    self.props.insert(key, sig);
                }
                McStmt::Script { code, inputs, span } => {
                    if self.script.is_some() {
                        return self.err(*span, "only one script per microcontroller");
                    }
                    let text = match code {
                        ScriptCode::Inline(s) => s.clone(),
                        ScriptCode::File(p, sp) => {
                            let path = self.dir.join(p);
                            self.files.read(&path).map_err(|e| Diag::new(&self.src, *sp, format!("cannot read {}: {e}", crate::normalize(&path))))?.1
                        }
                    };
                    if text.len() > 4096 {
                        let mut d = Diag::new(&self.src, *span, format!("script is {} characters; the game allows 4096", text.len()));
                        d.warning = false;
                        return Err(d);
                    }
                    let input = self.script_input(inputs, *span)?;
                    let c = self.add(T_LUA, 0);
                    c.object.set_attr("script", text);
                    let id = c.id();
                    if let Some(s) = input {
                        self.comp_mut(id).connect("in1", s.comp, s.node);
                    }
                    self.script = Some(id);
                }
                McStmt::Assign { .. } => {}
            }
        }
        Ok(())
    }

    fn items(&self, iter: &Expr) -> PResult<Vec<Value>> {
        match eval(&self.src, &self.env, iter)? {
            Value::List(v) | Value::Tuple(v) => Ok(v),
            v => self.err(iter.span, format!("cannot loop over a {}", v.type_name())),
        }
    }

    /// Packs input ports into the composite signal the script reads.
    fn script_input(&mut self, spec: &[(String, Span, Option<Expr>)], span: Span) -> PResult<Option<Sig>> {
        let mut base: Option<Sig> = None;
        let mut nums: Vec<(Sig, i64)> = vec![];
        let mut bools: Vec<(Sig, i64)> = vec![];
        if spec.is_empty() {
            // Default: number and bool inputs on channels 1, 2, … in declaration order.
            let ins: Vec<String> = self.port_order.iter().filter(|n| self.ports[*n].input).cloned().collect();
            for name in ins {
                let p = &self.ports[&name];
                let s = Sig { comp: p.bridge, node: 0, ty: p.ty };
                match p.ty {
                    NodeType::Number => nums.push((s, nums.len() as i64 + 1)),
                    NodeType::Bool => bools.push((s, bools.len() as i64 + 1)),
                    NodeType::Composite if base.is_none() => base = Some(s),
                    NodeType::Composite => return self.err(span, "several composite inputs: list the script inputs explicitly"),
                    _ => {}
                }
            }
            if base.is_some() && (!nums.is_empty() || !bools.is_empty()) {
                return self.err(span, "with a composite input, give each other input's channel: `{ input phys  input alt -> 18 }`");
            }
        } else {
            for (name, sp, ch) in spec {
                let Some(p) = self.ports.get(name) else { return self.err(*sp, format!("no input port `{name}`")) };
                if !p.input {
                    return self.err(*sp, format!("`{name}` is an output"));
                }
                let s = Sig { comp: p.bridge, node: 0, ty: p.ty };
                match (p.ty, ch) {
                    (NodeType::Composite, None) if base.is_none() => base = Some(s),
                    (NodeType::Composite, _) => return self.err(*sp, "only one composite input can be the base signal"),
                    (_, None) => return self.err(*sp, format!("`{name}` needs a channel: `input {name} -> 1`")),
                    (ty, Some(e)) => {
                        let c = num(&self.src, &self.env, e)?;
                        if !(1.0..=32.0).contains(&c) || c.fract() != 0.0 {
                            return self.err(e.span, "channels are 1..32");
                        }
                        match ty {
                            NodeType::Number => nums.push((s, c as i64)),
                            NodeType::Bool => bools.push((s, c as i64)),
                            _ => return self.err(*sp, "only number and bool inputs go on channels"),
                        }
                    }
                }
            }
        }
        let mut cur = base;
        for (list, ty) in [(nums, T_WRITE_NUM), (bools, T_WRITE_BOOL)] {
            for (s, ch) in list {
                let c = self.add(ty, -1);
                c.object.set_attr("count", "1");
                if ch > 1 {
                    c.object.set_attr("offset", (ch - 1).to_string());
                }
                let id = c.id();
                let w = self.comp_mut(id);
                if let Some(b) = cur {
                    w.connect("inc", b.comp, b.node);
                }
                w.connect("in1", s.comp, s.node);
                cur = Some(Sig { comp: id, node: 0, ty: NodeType::Composite });
            }
        }
        Ok(cur)
    }

    fn assign(&mut self, body: &[McStmt]) -> PResult<()> {
        for s in body {
            match s {
                McStmt::Let(n, e) => {
                    let v = eval(&self.src, &self.env, e)?;
                    self.env.set(n, v);
                }
                McStmt::For { pat, iter, body } => {
                    for it in self.items(iter)? {
                        self.env.push();
                        self.env.bind(&self.src, pat, it, iter.span)?;
                        let r = self.assign(body);
                        self.env.pop();
                        r?;
                    }
                }
                McStmt::Assign { target, value } => {
                    let name = self.port_name(target)?;
                    let Some(p) = self.ports.get(&name) else { return self.err(target.span, format!("no output port `{name}`")) };
                    if p.input {
                        return self.err(target.span, format!("`{name}` is an input"));
                    }
                    if p.assigned {
                        return self.err(target.span, format!("`{name}` is assigned twice"));
                    }
                    let (pty, bridge) = (p.ty, p.bridge);
                    let s = self.signal(value)?;
                    if s.ty != pty {
                        return self.err(value.span, format!("`{name}` is {}, the value is {}", pty.name(), s.ty.name()));
                    }
                    self.comp_mut(bridge).connect("in1", s.comp, s.node);
                    self.ports.get_mut(&name).unwrap().assigned = true;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A direct signal reference, if `e` is one.
    fn leaf(&mut self, e: &Expr) -> PResult<Option<Sig>> {
        match &e.kind {
            ExprKind::Ident(n) => {
                if self.env.get(n).is_some() && !self.ports.contains_key(n) {
                    return Ok(None);
                }
                if let Some(p) = self.ports.get(n) {
                    if !p.input {
                        return self.err(e.span, format!("`{n}` is an output; outputs cannot be read"));
                    }
                    return Ok(Some(Sig { comp: p.bridge, node: 0, ty: p.ty }));
                }
                if let Some(s) = self.props.get(&node_key(n)) {
                    return Ok(Some(*s));
                }
                if n == "script" {
                    let Some(id) = self.script else { return self.err(e.span, "no script declared") };
                    return Ok(Some(Sig { comp: id, node: 0, ty: NodeType::Composite }));
                }
                self.err(e.span, format!("unknown signal `{n}`"))
            }
            ExprKind::Field(base, f) if matches!(&base.kind, ExprKind::Ident(s) if s == "script") => {
                // script.video: the script's video output (what onDraw draws).
                let Some(sid) = self.script else { return self.err(e.span, "no script declared") };
                if f != "video" {
                    return self.err(e.span, format!("unknown `script.{f}` (script.video, script.out[ch], script.bool[ch])"));
                }
                Ok(Some(Sig { comp: sid, node: 1, ty: NodeType::Video }))
            }
            ExprKind::Index(b, idx) => {
                // script.out[i] / script.bool[i] / port[i]
                if let ExprKind::Field(base, f) = &b.kind {
                    if matches!(&base.kind, ExprKind::Ident(s) if s == "script") {
                        let Some(sid) = self.script else { return self.err(e.span, "no script declared") };
                        let ch = num(&self.src, &self.env, idx)? as i64;
                        if !(1..=32).contains(&ch) {
                            return self.err(idx.span, "channels are 1..32");
                        }
                        let boolean = match f.as_str() {
                            "out" => false,
                            "bool" => true,
                            _ => return self.err(b.span, "use `script.out[ch]` (number) or `script.bool[ch]`"),
                        };
                        if let Some(id) = self.script_reads.get(&(boolean, ch)) {
                            return Ok(Some(Sig { comp: *id, node: 0, ty: if boolean { NodeType::Bool } else { NodeType::Number } }));
                        }
                        let c = self.add(if boolean { T_READ_BOOL } else { T_READ_NUM }, 1);
                        if ch > 1 {
                            c.object.set_attr("i", (ch - 1).to_string());
                        }
                        let id = c.id();
                        self.comp_mut(id).connect("in1", sid, 0);
                        self.script_reads.insert((boolean, ch), id);
                        return Ok(Some(Sig { comp: id, node: 0, ty: if boolean { NodeType::Bool } else { NodeType::Number } }));
                    }
                }
                if let ExprKind::Ident(n) = &b.kind {
                    if self.env.get(n).is_none() || self.ports.keys().any(|k| k.starts_with(n.as_str())) {
                        let key = format!("{n}{}", eval(&self.src, &self.env, idx)?.key());
                        if let Some(p) = self.ports.get(&key) {
                            if !p.input {
                                return self.err(e.span, format!("`{key}` is an output; outputs cannot be read"));
                            }
                            return Ok(Some(Sig { comp: p.bridge, node: 0, ty: p.ty }));
                        }
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    fn signal(&mut self, e: &Expr) -> PResult<Sig> {
        if let Some(s) = self.leaf(e)? {
            return Ok(s);
        }
        let mut leaves: Vec<Sig> = vec![];
        let text = self.func_text(e, &mut leaves)?;
        if leaves.len() > 8 {
            return self.err(e.span, format!("expression reads {} signals; a function block takes at most 8", leaves.len()));
        }
        if leaves.iter().any(|s| s.ty != NodeType::Number) {
            return self.err(e.span, "only number signals can be used in arithmetic");
        }
        let ty = match leaves.len() {
            0 | 1 => T_FUNC1,
            2 | 3 => T_FUNC3,
            _ => T_FUNC8,
        };
        let c = self.add(ty, 2);
        c.object.set_attr("e", &text);
        let id = c.id();
        for (i, s) in leaves.iter().enumerate() {
            self.comp_mut(id).connect(&format!("in{}", i + 1), s.comp, s.node);
        }
        Ok(Sig { comp: id, node: 0, ty: NodeType::Number })
    }

    /// Renders an expression in the game's function syntax; signals become x, y, z, w, a, b, c, d.
    fn func_text(&mut self, e: &Expr, leaves: &mut Vec<Sig>) -> PResult<String> {
        if let Some(s) = self.leaf(e)? {
            let i = match leaves.iter().position(|x| *x == s) {
                Some(i) => i,
                None => {
                    leaves.push(s);
                    leaves.len() - 1
                }
            };
            return Ok(VARS.get(i).copied().unwrap_or("?").to_string());
        }
        Ok(match &e.kind {
            ExprKind::Binary(op, a, b) => {
                let (x, y) = (self.func_text(a, leaves)?, self.func_text(b, leaves)?);
                format!("({x}{op}{y})")
            }
            ExprKind::Unary(op, a) => format!("({op}{})", self.func_text(a, leaves)?),
            ExprKind::Call(name, args) => {
                let mut parts = vec![];
                for a in args {
                    parts.push(self.func_text(a, leaves)?);
                }
                format!("{name}({})", parts.join(","))
            }
            _ => match eval(&self.src, &self.env, e)? {
                Value::Num(n) => {
                    let s = swb_vehicle::fmt_f(n);
                    if n < 0.0 { format!("({s})") } else { s }
                }
                v => return self.err(e.span, format!("a {} cannot be used in a signal expression", v.type_name())),
            },
        })
    }
}
