//! Runs a microcontroller graph tick by tick. Component types: docs/mc-components.md.

use crate::expr::{self, Expr};
use crate::lua::{Properties, Script};
use crate::value::Value;
use std::collections::HashMap;
use swb_vehicle::{McComp, Microcontroller};

pub const TICK: f32 = 1.0 / 60.0;

enum Kind {
    BridgeIn,
    BridgeOut,
    Not,
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Add,
    Sub,
    Mul,
    Div,
    Func(Expr),
    BoolFunc(Expr),
    Clamp(f32, f32),
    Threshold(f32, f32),
    Invert,
    Abs,
    Const(Value),
    Gt,
    Lt,
    Switchbox,
    Pid { kp: f32, ki: f32, kd: f32, integral: f32, prev_err: f32 },
    SrLatch { q: bool },
    Capacitor { charge_s: f32, discharge_s: f32, level: f32, on: bool },
    Blinker { on_s: f32, off_s: f32, t: f32 },
    PushToggle { state: bool, prev: bool },
    ReadBool(usize),
    ReadNum(usize),
    Counter { value: f32, inc: f32, min: f32, max: f32, reset: f32, clamp: bool },
    WriteNum { count: usize, offset: usize },
    WriteBool { count: usize, offset: usize },
    Equal(f32),
    Sink,
    Pulse { mode: i64, prev: bool },
    Timer { kind: TimerKind, ticks_unit: bool, t: f32, out: bool },
    Lua(Box<Script>),
    StreamSwitch,
}

#[derive(Clone, Copy, PartialEq)]
enum TimerKind {
    OnDelay,
    OffDelay,
    Retentive,
}

struct Node {
    id: i64,
    kind: Kind,
    /// inN -> (source node, source output)
    ins: Vec<Option<(usize, usize)>>,
    inc: Option<(usize, usize)>,
}

/// A problem found while loading a chip (it still runs; the component outputs nothing).
#[derive(Debug, Clone)]
pub struct Warning(pub String);

pub struct McRuntime {
    pub name: String,
    nodes: Vec<Node>,
    prev: Vec<[Value; 2]>,
    cur: Vec<[Value; 2]>,
    /// For each external port (index into `Microcontroller::nodes`): its bridge node.
    port_node: Vec<usize>,
    port_input: Vec<bool>,
    pub tick_count: u64,
    pub log: Vec<String>,
}

fn f(c: &McComp, name: &str) -> f32 {
    c.value(name).unwrap_or(0.0) as f32
}

fn attr_f(c: &McComp, name: &str, default: f32) -> f32 {
    c.attr(name).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

impl McRuntime {
    pub fn new(mc: &Microcontroller) -> (McRuntime, Vec<Warning>) {
        let mut warnings = vec![];
        let all: Vec<(&McComp, bool)> = mc.bridges.iter().map(|c| (c, true)).chain(mc.components.iter().map(|c| (c, false))).collect();
        let idx: HashMap<i64, usize> = all.iter().enumerate().map(|(i, (c, _))| (c.id(), i)).collect();

        // Properties for Lua (by name), from the property components.
        let mut props = Properties::default();
        for c in &mc.components {
            let name = c.attr("n").or_else(|| c.attr("name")).unwrap_or_default();
            match c.ty {
                34 | 19 => {
                    props.numbers.insert(name, f(c, "v"));
                }
                20 => {
                    props.numbers.insert(name, attr_f(c, "v", 0.0));
                }
                33 => {
                    props.bools.insert(name, c.attr("v").as_deref() == Some("true"));
                }
                58 => {
                    props.texts.insert(name, c.attr("v").unwrap_or_default());
                }
                _ => {}
            }
        }

        let mut nodes = Vec::with_capacity(all.len());
        for (c, is_bridge) in &all {
            let kind = if *is_bridge {
                if c.ty % 2 == 0 { Kind::BridgeIn } else { Kind::BridgeOut }
            } else {
                match Self::kind(c, &props) {
                    Ok(k) => k,
                    Err(msg) => {
                        warnings.push(Warning(format!("`{}` component {} (type {}): {msg}", mc.name, c.id(), c.ty)));
                        Kind::Sink
                    }
                }
            };
            let mut ins = vec![];
            let mut inc = None;
            for i in c.inputs().filter(|i| i.component_id != 0) {
                let Some(&src) = idx.get(&i.component_id) else {
                    warnings.push(Warning(format!("`{}` component {}: input from missing component {}", mc.name, c.id(), i.component_id)));
                    continue;
                };
                let link = Some((src, i.node_index.clamp(0, 1) as usize));
                if i.slot == "inc" {
                    inc = link;
                } else if let Some(n) = i.slot.strip_prefix("in").and_then(|n| n.parse::<usize>().ok()) {
                    if ins.len() < n {
                        ins.resize(n, None);
                    }
                    ins[n - 1] = link;
                }
            }
            nodes.push(Node { id: c.id(), kind, ins, inc });
        }

        let mut port_node = vec![];
        let mut port_input = vec![];
        for n in &mc.nodes {
            match idx.get(&n.component_id) {
                Some(&i) => port_node.push(i),
                None => {
                    warnings.push(Warning(format!("`{}` port {} has no bridge component", mc.name, n.label)));
                    port_node.push(usize::MAX);
                }
            }
            port_input.push(n.input);
        }
        let n = nodes.len();
        let mut rt = McRuntime {
            name: mc.name.clone(),
            nodes,
            prev: vec![[Value::None; 2]; n],
            cur: vec![[Value::None; 2]; n],
            port_node,
            port_input,
            tick_count: 0,
            log: vec![],
        };
        // Constants hold their value from the start.
        for i in 0..n {
            if let Kind::Const(v) = rt.nodes[i].kind {
                rt.cur[i][0] = v;
            }
        }
        (rt, warnings)
    }

    fn kind(c: &McComp, props: &Properties) -> Result<Kind, String> {
        let func = |boolean: bool| -> Result<Expr, String> { expr::parse(&c.attr("e").unwrap_or_default(), boolean).map_err(|e| e.to_string()) };
        Ok(match c.ty {
            0 => Kind::Not,
            1 => Kind::And,
            2 => Kind::Or,
            3 => Kind::Xor,
            4 => Kind::Nand,
            5 => Kind::Nor,
            6 => Kind::Add,
            7 => Kind::Sub,
            8 => Kind::Mul,
            9 => Kind::Div,
            10 | 36 | 45 => Kind::Func(func(false)?),
            46 | 47 => Kind::BoolFunc(func(true)?),
            11 => Kind::Clamp(f(c, "min"), f(c, "max")),
            12 => Kind::Threshold(f(c, "min"), f(c, "max")),
            14 => Kind::Invert,
            35 => Kind::Abs,
            15 => Kind::Const(Value::Num(f(c, "n"))),
            16 => Kind::Const(Value::Bool(true)),
            17 => Kind::Gt,
            18 => Kind::Lt,
            19 | 34 => Kind::Const(Value::Num(f(c, "v"))),
            20 => Kind::Const(Value::Num(attr_f(c, "v", 0.0))),
            33 => Kind::Const(Value::Bool(c.attr("v").as_deref() == Some("true"))),
            22 => Kind::Switchbox,
            23 => Kind::Pid { kp: f(c, "kp"), ki: f(c, "ki"), kd: f(c, "kd"), integral: 0.0, prev_err: 0.0 },
            24 => Kind::SrLatch { q: false },
            26 => Kind::Capacitor { charge_s: attr_f(c, "ct", 1.0), discharge_s: attr_f(c, "dt", 1.0), level: 0.0, on: false },
            27 => Kind::Blinker { on_s: attr_f(c, "on", 1.0), off_s: attr_f(c, "off", 1.0), t: 0.0 },
            28 => Kind::PushToggle { state: false, prev: false },
            29 => Kind::ReadBool(attr_f(c, "i", 0.0) as usize + 1),
            31 => Kind::ReadNum(attr_f(c, "i", 0.0) as usize + 1),
            37 => Kind::Counter {
                value: f(c, "r"),
                inc: f(c, "i"),
                min: f(c, "min"),
                max: f(c, "max"),
                reset: f(c, "r"),
                clamp: c.attr("m").as_deref() == Some("1"),
            },
            40 => Kind::WriteNum { count: attr_f(c, "count", 1.0) as usize, offset: attr_f(c, "offset", 0.0) as usize },
            41 => Kind::WriteBool { count: attr_f(c, "count", 1.0) as usize, offset: attr_f(c, "offset", 0.0) as usize },
            42 => Kind::Equal(f(c, "e")),
            43 | 44 | 58 => Kind::Sink,
            48 => Kind::Pulse { mode: attr_f(c, "m", 0.0) as i64, prev: false },
            49 => Kind::Timer { kind: TimerKind::OnDelay, ticks_unit: c.attr("u").as_deref() == Some("1"), t: 0.0, out: false },
            50 => Kind::Timer { kind: TimerKind::OffDelay, ticks_unit: c.attr("u").as_deref() == Some("1"), t: 0.0, out: false },
            51 => Kind::Timer { kind: TimerKind::Retentive, ticks_unit: c.attr("u").as_deref() == Some("1"), t: 0.0, out: false },
            56 => Kind::Lua(Box::new(Script::new(&c.attr("script").unwrap_or_default(), props.clone())?)),
            57 | 59 => Kind::StreamSwitch,
            t => return Err(format!("unsupported component type {t} (see docs/mc-components.md)")),
        })
    }

    /// Advances one tick. `inputs[i]` is the value on external port i (ignored for outputs).
    pub fn tick(&mut self, inputs: &[Value]) {
        std::mem::swap(&mut self.prev, &mut self.cur);
        // External inputs land on their bridges this tick.
        for (p, &node) in self.port_node.iter().enumerate() {
            if self.port_input[p] && node != usize::MAX {
                self.cur[node] = [inputs.get(p).copied().unwrap_or_default(), Value::None];
            }
        }
        for i in 0..self.nodes.len() {
            if matches!(self.nodes[i].kind, Kind::BridgeIn) {
                continue;
            }
            let out = self.step(i);
            self.cur[i] = out;
        }
        self.tick_count += 1;
    }

    /// Value on external port i after the last tick (outputs; inputs echo what was given).
    pub fn port(&self, i: usize) -> Value {
        match self.port_node.get(i) {
            Some(&n) if n != usize::MAX => self.cur[n][0],
            _ => Value::None,
        }
    }

    pub fn port_count(&self) -> usize {
        self.port_node.len()
    }

    /// Lua errors, by component id.
    pub fn script_errors(&self) -> Vec<(i64, String)> {
        self.nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Kind::Lua(s) => s.error.clone().map(|e| (n.id, e)),
                _ => None,
            })
            .collect()
    }

    /// HTTP requests made by scripts this tick.
    pub fn take_http_requests(&mut self) -> Vec<(u16, String)> {
        let mut v = vec![];
        for n in &mut self.nodes {
            if let Kind::Lua(s) = &mut n.kind {
                v.extend(s.take_http_requests());
            }
        }
        v
    }

    pub fn http_reply(&mut self, port: u16, request: &str, body: &str) {
        for n in &mut self.nodes {
            if let Kind::Lua(s) = &mut n.kind {
                s.http_reply(port, request, body);
            }
        }
    }

    pub fn draw(&mut self, w: u32, h: u32) -> Vec<crate::lua::DrawOp> {
        let mut v = vec![];
        for n in &mut self.nodes {
            if let Kind::Lua(s) = &mut n.kind {
                v.extend(s.draw(w, h));
            }
        }
        v
    }

    fn step(&mut self, i: usize) -> [Value; 2] {
        let prev = &self.prev;
        let node = &self.nodes[i];
        let width = node.ins.len().max(8);
        let vals: Vec<Value> = (0..width).map(|k| node.ins.get(k).copied().flatten().map(|(s, o)| prev[s][o]).unwrap_or_default()).collect();
        let base = node.inc.map(|(s, o)| prev[s][o].as_comp()).unwrap_or_default();
        let get = |k: usize| -> Value { vals.get(k).copied().unwrap_or_default() };
        let b = |k: usize| get(k).as_bool();
        let n = |k: usize| get(k).as_num();
        let one = |v: Value| [v, Value::None];
        let node = &mut self.nodes[i];
        match &mut node.kind {
            Kind::BridgeIn => [Value::None; 2],
            Kind::BridgeOut => one(get(0)),
            Kind::Not => one(Value::Bool(!b(0))),
            Kind::And => one(Value::Bool(b(0) && b(1))),
            Kind::Or => one(Value::Bool(b(0) || b(1))),
            Kind::Xor => one(Value::Bool(b(0) ^ b(1))),
            Kind::Nand => one(Value::Bool(!(b(0) && b(1)))),
            Kind::Nor => one(Value::Bool(!(b(0) || b(1)))),
            Kind::Add => one(Value::Num(n(0) + n(1))),
            Kind::Sub => one(Value::Num(n(0) - n(1))),
            Kind::Mul => one(Value::Num(n(0) * n(1))),
            Kind::Div => one(Value::Num(n(0) / n(1))),
            Kind::Func(e) => {
                let v: [f32; 8] = std::array::from_fn(n);
                one(Value::Num(e.eval(&v)))
            }
            Kind::BoolFunc(e) => {
                let v: [bool; 8] = std::array::from_fn(b);
                one(Value::Bool(e.eval_bool(&v)))
            }
            Kind::Clamp(lo, hi) => one(Value::Num(n(0).max(*lo).min(*hi))),
            Kind::Threshold(lo, hi) => one(Value::Bool(n(0) >= *lo && n(0) <= *hi)),
            Kind::Invert => one(Value::Num(-n(0))),
            Kind::Abs => one(Value::Num(n(0).abs())),
            Kind::Const(v) => one(*v),
            Kind::Gt => one(Value::Bool(n(0) > n(1))),
            Kind::Lt => one(Value::Bool(n(0) < n(1))),
            Kind::Switchbox => one(Value::Num(if b(2) { n(0) } else { n(1) })),
            Kind::Pid { kp, ki, kd, integral, prev_err } => {
                if !b(2) {
                    *integral = 0.0;
                    *prev_err = 0.0;
                    return one(Value::Num(0.0));
                }
                let e = n(0) - n(1);
                *integral += e * *ki;
                let d = (e - *prev_err) * *kd;
                *prev_err = e;
                one(Value::Num(*kp * e + *integral + d))
            }
            Kind::SrLatch { q } => {
                if b(0) {
                    *q = true;
                }
                if b(1) {
                    *q = false;
                }
                [Value::Bool(*q), Value::Bool(!*q)]
            }
            Kind::Capacitor { charge_s, discharge_s, level, on } => {
                if b(0) {
                    *level = (*level + TICK / charge_s.max(TICK)).min(1.0);
                } else {
                    *level = (*level - TICK / discharge_s.max(TICK)).max(0.0);
                }
                if *level >= 1.0 {
                    *on = true;
                }
                if *level <= 0.0 {
                    *on = false;
                }
                one(Value::Bool(*on))
            }
            Kind::Blinker { on_s, off_s, t } => {
                if !b(0) {
                    *t = 0.0;
                    return one(Value::Bool(false));
                }
                let period = (*on_s + *off_s).max(TICK);
                let phase = *t % period;
                *t += TICK;
                one(Value::Bool(phase < *on_s))
            }
            Kind::PushToggle { state, prev } => {
                let x = b(0);
                if x && !*prev {
                    *state = !*state;
                }
                *prev = x;
                one(Value::Bool(*state))
            }
            Kind::ReadBool(ch) => one(Value::Bool(get(0).as_comp().bool(*ch))),
            Kind::ReadNum(ch) => one(Value::Num(get(0).as_comp().num(*ch))),
            Kind::Counter { value, inc, min, max, reset, clamp } => {
                if b(0) {
                    *value += *inc;
                }
                if b(1) {
                    *value -= *inc;
                }
                if *clamp {
                    *value = value.max(*min).min(*max);
                } else if *max > *min {
                    let span = *max - *min;
                    if *value > *max {
                        *value -= span;
                    }
                    if *value < *min {
                        *value += span;
                    }
                }
                if b(2) {
                    *value = *reset;
                }
                one(Value::Num(*value))
            }
            Kind::WriteNum { count, offset } => {
                let mut c = base;
                for k in 0..*count {
                    c.set_num(*offset + k + 1, n(k));
                }
                one(Value::Comp(c))
            }
            Kind::WriteBool { count, offset } => {
                let mut c = base;
                for k in 0..*count {
                    c.set_bool(*offset + k + 1, b(k));
                }
                one(Value::Comp(c))
            }
            Kind::Equal(eps) => one(Value::Bool((n(0) - n(1)).abs() <= eps.abs().max(f32::EPSILON))),
            Kind::Sink => [Value::None; 2],
            Kind::Pulse { mode, prev } => {
                let x = b(0);
                let out = match mode {
                    0 => x && !*prev,
                    1 => !x && *prev,
                    _ => x != *prev,
                };
                *prev = x;
                one(Value::Bool(out))
            }
            Kind::Timer { kind, ticks_unit, t, out } => {
                let duration = n(1);
                let step = if *ticks_unit { 1.0 } else { TICK };
                let en = b(0);
                match kind {
                    TimerKind::OnDelay => {
                        *t = if en { *t + step } else { 0.0 };
                        *out = en && *t >= duration;
                    }
                    TimerKind::OffDelay => {
                        if en {
                            *t = 0.0;
                            *out = true;
                        } else {
                            *t += step;
                            *out = *t < duration;
                        }
                    }
                    TimerKind::Retentive => {
                        if b(2) {
                            *t = 0.0;
                        } else if en {
                            *t += step;
                        }
                        *out = *t >= duration;
                    }
                }
                one(Value::Bool(*out))
            }
            Kind::Lua(s) => {
                let input = get(0).as_comp();
                let o = s.tick(input);
                [Value::Comp(o), Value::Video(node.id as u32)]
            }
            Kind::StreamSwitch => one(if b(2) { get(0) } else { get(1) }),
        }
    }
}
