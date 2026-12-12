//! Compiles `vehicle` items into `swb_vehicle::Vehicle`.

use crate::eval::*;
use crate::syntax::*;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use swb_catalog::{Catalog, NodeType, PropKind};
use swb_vehicle::{Body, Component, Link, Microcontroller, Rot, Vehicle};
use swb_xml::Element;

/// `<o>` attributes that are written as given: colours and surface paint.
pub const STRUCTURAL: &[&str] = &["sc", "bc", "ac", "bc2", "bc3", "ac2", "ac3", "gc", "gca"];

/// Short names for common parts.
pub fn part_alias(name: &str) -> &str {
    match name {
        "block" => "01_block",
        "wedge" => "02_wedge",
        "pyramid" => "03_pyramid",
        "inv_pyramid" => "04_invpyramid",
        "weight" => "01_block_weight",
        other => other,
    }
}

/// Node label as written in SWBL: bracketed editor hints dropped, lower snake_case.
/// `Axis 1 [$[action_left]]/[$[action_right]]` -> `axis_1`.
pub fn node_key(label: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for c in label.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ if depth > 0 => {}
            c if c.is_ascii_alphanumeric() => s.push(c.to_ascii_lowercase()),
            _ => {
                if !s.ends_with('_') {
                    s.push('_')
                }
            }
        }
    }
    s.trim_matches('_').to_string()
}

/// SWBL names for a part's nodes: `node_key`, made unique with `_in`/`_out`, then `_2`, `_3`….
pub fn node_keys(nodes: &[(String, bool)]) -> Vec<String> {
    let base: Vec<String> = nodes.iter().map(|(l, _)| node_key(l)).collect();
    let mut keys: Vec<String> = base
        .iter()
        .zip(nodes)
        .map(|(k, (_, input))| {
            if base.iter().filter(|b| *b == k).count() > 1 { format!("{k}_{}", if *input { "in" } else { "out" }) } else { k.clone() }
        })
        .collect();
    for i in 0..keys.len() {
        let dups: Vec<usize> = (0..keys.len()).filter(|&j| keys[j] == keys[i]).collect();
        if dups.len() > 1 {
            for (n, &j) in dups.iter().enumerate().skip(1) {
                keys[j] = format!("{}_{}", keys[j], n + 1);
            }
        }
    }
    keys
}

pub fn part_node_infos(p: &swb_catalog::Part) -> Vec<NodeInfo> {
    let keys = node_keys(&p.nodes.iter().map(|n| (n.label.clone(), n.input)).collect::<Vec<_>>());
    p.nodes
        .iter()
        .zip(keys)
        .map(|(n, key)| NodeInfo { key, label: n.label.clone(), ty: n.ty, input: n.input, pos: n.pos, face: swb_catalog::orientation_vec(n.orientation) })
        .collect()
}

pub fn mc_node_infos(m: &Microcontroller) -> Vec<NodeInfo> {
    let keys = node_keys(&m.nodes.iter().map(|n| (n.label.clone(), n.input)).collect::<Vec<_>>());
    m.nodes
        .iter()
        .zip(keys)
        .map(|(n, key)| NodeInfo { key, label: n.label.clone(), ty: n.ty, input: n.input, pos: [n.pos[0], 0, n.pos[1]], face: [0, -1, 0] })
        .collect()
}

#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub key: String,
    pub label: String,
    pub ty: NodeType,
    pub input: bool,
    /// Part-space voxel.
    pub pos: [i32; 3],
    /// Part-space face direction.
    pub face: [i32; 3],
}

struct Placed {
    /// Body created for this part's child half (multi-body parts).
    child_body: Option<usize>,
    body: usize,
    index: usize,
    name: String,
    nodes: Vec<NodeInfo>,
    /// Vehicle-space voxels.
    voxels: Vec<[i32; 3]>,
    span: Span,
}

pub struct VehicleCompiler<'a> {
    pub cat: &'a Catalog,
    pub src: Rc<Source>,
    pub mcs: &'a HashMap<String, Microcontroller>,
    env: Env,
    vehicle: Vehicle,
    placed: Vec<Placed>,
    names: HashMap<String, Named>,
    paint: Option<String>,
    links: Vec<(Link, Span)>,
    body: usize,
    pub warnings: Vec<Diag>,
}

enum Named {
    One(usize),
    Many(BTreeMap<String, usize>),
}

/// Rotation from `facing` (part +z) and `up` (part +y).
pub fn orientation(src: &Rc<Source>, env: &Env, o: &Orient, span: Span) -> PResult<Rot> {
    let facing = match &o.facing {
        Some(e) => Some((ivec(src, env, e)?, e.span)),
        None => None,
    };
    let up = match &o.up {
        Some(e) => Some((ivec(src, env, e)?, e.span)),
        None => None,
    };
    let unit = |(v, sp): ([i32; 3], Span)| -> PResult<[i32; 3]> {
        if v.iter().map(|x| x.abs()).sum::<i32>() == 1 {
            Ok(v)
        } else {
            Err(Diag::new(src, sp, "direction must be one of +x, -x, +y, -y, +z, -z"))
        }
    };
    let f = match facing {
        Some(f) => unit(f)?,
        None => [0, 0, 1],
    };
    let u = match up {
        Some(u) => unit(u)?,
        None if f[1] != 0 => [0, 0, 1],
        None => [0, 1, 0],
    };
    Rot::from_up_forward(u, f).ok_or_else(|| Diag::new(src, span, "`facing` and `up` must be perpendicular"))
}

impl<'a> VehicleCompiler<'a> {
    pub fn new(cat: &'a Catalog, src: Rc<Source>, mcs: &'a HashMap<String, Microcontroller>) -> Self {
        VehicleCompiler {
            cat,
            src,
            mcs,
            env: Env::new(),
            vehicle: Vehicle::default(),
            placed: vec![],
            names: HashMap::new(),
            paint: None,
            links: vec![],
            body: 0,
            warnings: vec![],
        }
    }

    fn err<T>(&self, span: Span, msg: impl Into<String>) -> PResult<T> {
        Err(Diag::new(&self.src, span, msg))
    }

    pub fn compile(mut self, body: &[Stmt]) -> PResult<(Vehicle, Vec<Diag>)> {
        self.vehicle.bodies.push(Body { unique_id: 1, attrs: vec![], extra: vec![], components: vec![] });
        self.stmts(body)?;
        self.check_overlaps()?;
        self.vehicle.links = self.links.iter().map(|(l, _)| *l).collect();
        let max = self.vehicle.bodies.len();
        self.vehicle.set_attr("bodies_id", max.to_string());
        Ok((self.vehicle, self.warnings))
    }

    fn stmts(&mut self, body: &[Stmt]) -> PResult<()> {
        for s in body {
            self.stmt(s)?;
        }
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> PResult<()> {
        match s {
            Stmt::PaintDefault(c, _) => self.paint = Some(c.clone()),
            Stmt::Let(n, e) => {
                let v = eval(&self.src, &self.env, e)?;
                self.env.set(n, v);
            }
            Stmt::For { pat, iter, body } => {
                let items = match eval(&self.src, &self.env, iter)? {
                    Value::List(v) | Value::Tuple(v) => v,
                    v => return self.err(iter.span, format!("cannot loop over a {}", v.type_name())),
                };
                for it in items {
                    self.env.push();
                    self.env.bind(&self.src, pat, it, iter.span)?;
                    let r = self.stmts(body);
                    self.env.pop();
                    r?;
                }
            }
            Stmt::Fill { part, part_span, from, to, orient, paint } => {
                let id = part_alias(part);
                let p = self.part(id, *part_span)?;
                if p.voxels.len() > 1 {
                    return self.err(*part_span, format!("`fill` needs a 1-voxel part; `{id}` has {} voxels", p.voxels.len()));
                }
                let (a, b) = (ivec(&self.src, &self.env, from)?, ivec(&self.src, &self.env, to)?);
                let rot = orientation(&self.src, &self.env, orient, *part_span)?;
                let span = Span { start: part_span.start, end: to.span.end };
                for x in a[0].min(b[0])..=a[0].max(b[0]) {
                    for y in a[1].min(b[1])..=a[1].max(b[1]) {
                        for z in a[2].min(b[2])..=a[2].max(b[2]) {
                            self.place(id, [x, y, z], rot, paint.clone(), &[], span, None)?;
                        }
                    }
                }
            }
            Stmt::Place { target, part, part_span, at, orient, paint, props } => {
                let id = part_alias(part);
                self.part(id, *part_span)?;
                let vp = ivec(&self.src, &self.env, at)?;
                let rot = orientation(&self.src, &self.env, orient, *part_span)?;
                let mut pv = Vec::new();
                for (k, sp, e) in props {
                    pv.push((k.clone(), *sp, eval(&self.src, &self.env, e)?));
                }
                let idx = self.place(id, vp, rot, paint.clone(), &pv, *part_span, None)?;
                if let Some(t) = target {
                    self.name(t, idx)?;
                }
            }
            Stmt::PlaceMc { target, mc, mc_span, at, orient } => {
                let Some(m) = self.mcs.get(mc) else {
                    let known: Vec<_> = self.mcs.keys().cloned().collect();
                    return self.err(*mc_span, format!("unknown microcontroller `{mc}` (known: {})", known.join(", ")));
                };
                let m = m.clone();
                let vp = ivec(&self.src, &self.env, at)?;
                let rot = orientation(&self.src, &self.env, orient, *mc_span)?;
                let idx = self.place("microprocessor", vp, rot, None, &[], *mc_span, Some(m))?;
                if let Some(t) = target {
                    self.name(t, idx)?;
                }
            }
            Stmt::Wire { from, to, span } => self.wire(from, to, *span)?,
            Stmt::On { target, body } => {
                let idx = self.component_ref(target)?;
                let Some(cb) = self.placed[idx].child_body else {
                    return self.err(target.span, format!("`{}` is not a multi-body part (pivot, hinge, piston…)", self.placed[idx].name));
                };
                let saved = self.body;
                self.body = cb;
                let r = self.stmts(body);
                self.body = saved;
                r?;
            }
        }
        Ok(())
    }

    fn part(&self, id: &str, span: Span) -> PResult<&'a swb_catalog::Part> {
        match self.cat.part(id) {
            Some(p) => Ok(p),
            None => {
                let mut sugg: Vec<&str> = self.cat.search(id).map(|p| p.id.as_str()).take(6).collect();
                if sugg.is_empty() {
                    sugg = self.cat.parts.keys().filter(|k| k.contains(id.split('_').next().unwrap_or(id))).map(|s| s.as_str()).take(6).collect();
                }
                let hint = if sugg.is_empty() { String::new() } else { format!(" (did you mean: {}?)", sugg.join(", ")) };
                self.err(span, format!("unknown part `{id}`{hint}"))
            }
        }
    }

    fn name(&mut self, t: &Target, idx: usize) -> PResult<()> {
        let display = match &t.index {
            None => {
                if self.names.contains_key(&t.name) {
                    return self.err(t.span, format!("`{}` is already defined", t.name));
                }
                self.names.insert(t.name.clone(), Named::One(idx));
                t.name.clone()
            }
            Some(ie) => {
                let key = eval(&self.src, &self.env, ie)?.key();
                let entry = self.names.entry(t.name.clone()).or_insert_with(|| Named::Many(BTreeMap::new()));
                match entry {
                    Named::Many(m) => {
                        if m.insert(key.clone(), idx).is_some() {
                            return self.err(t.span, format!("`{}[{key}]` is already defined", t.name));
                        }
                    }
                    Named::One(_) => return self.err(t.span, format!("`{}` is a single part, not a list", t.name)),
                }
                format!("{}[{key}]", t.name)
            }
        };
        self.placed[idx].name = display;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        id: &str,
        vp: [i32; 3],
        rot: Rot,
        paint: Option<String>,
        props: &[(String, Span, Value)],
        span: Span,
        mc: Option<Microcontroller>,
    ) -> PResult<usize> {
        let p = self.cat.part(id).expect("checked");
        let mut c = Component::new(id, vp, rot);
        let surfaces = match &mc {
            Some(m) => m.surface_count() as usize,
            None => p.surfaces.len(),
        };
        if let Some(col) = paint.or_else(|| self.paint.clone()) {
            c.props.push(("bc".into(), col.clone()));
            c.props.push(("ac".into(), col));
        }
        c.props.push(("sc".into(), surfaces.to_string()));
        for (k, sp, v) in props {
            self.set_prop(&mut c, p, k, *sp, v)?;
        }
        let (nodes, local_voxels): (Vec<NodeInfo>, Vec<[i32; 3]>) = match &mc {
            Some(m) => (
                mc_node_infos(m),
                (0..m.width).flat_map(|x| (0..m.length).map(move |z| [x, 0, z])).collect(),
            ),
            None => (
                part_node_infos(p),
                if p.voxels.is_empty() { vec![[0, 0, 0]] } else { p.voxels.iter().map(|v| v.pos).collect() },
            ),
        };
        c.microcontroller = mc;
        let voxels = local_voxels.iter().map(|v| c.to_vehicle(*v)).collect();
        let body = self.body;
        self.vehicle.bodies[body].components.push(c.clone());
        let index = self.vehicle.bodies[body].components.len() - 1;
        self.placed.push(Placed { child_body: None, body, index, name: id.to_string(), nodes, voxels, span });
        let me = self.placed.len() - 1;

        // Multi-body parts: the child half goes on a new body.
        if let Some(ch) = &p.child {
            let cp = self.cat.part(&ch.part).ok_or_else(|| Diag::new(&self.src, span, format!("catalog has no child part `{}`", ch.part)))?;
            let cvp = c.to_vehicle(ch.voxel_location);
            let mut cc = Component::new(ch.part.clone(), cvp, rot);
            cc.props.push(("sc".into(), cp.surfaces.len().to_string()));
            let uid = self.vehicle.bodies.len() as i64 + 1;
            self.vehicle.bodies.push(Body { unique_id: uid, attrs: vec![], extra: vec![], components: vec![cc.clone()] });
            let voxels = if cp.voxels.is_empty() { vec![cvp] } else { cp.voxels.iter().map(|v| cc.to_vehicle(v.pos)).collect() };
            let nodes = part_node_infos(cp);
            let cb = self.vehicle.bodies.len() - 1;
            self.placed[me].child_body = Some(cb);
            self.placed.push(Placed { child_body: None, body: cb, index: 0, name: format!("{}(child)", ch.part), nodes, voxels, span });
        }
        Ok(me)
    }

    fn set_prop(&mut self, c: &mut Component, p: &swb_catalog::Part, k: &str, sp: Span, v: &Value) -> PResult<()> {
        let text = match v {
            Value::Color(c) => c.clone(),
            other => other.to_string(),
        };
        if k == "paint" || k == "color" {
            let Value::Color(col) = v else { return self.err(sp, "paint needs a colour like #FF7F27") };
            c.props.retain(|(n, _)| n != "bc" && n != "ac");
            c.props.insert(0, ("ac".into(), col.clone()));
            c.props.insert(0, ("bc".into(), col.clone()));
            return Ok(());
        }
        if STRUCTURAL.contains(&k) {
            c.props.retain(|(n, _)| n != k);
            c.props.push((k.to_string(), text));
            return Ok(());
        }
        if let Some(ck) = k.strip_prefix("c_") {
            c.c_attrs.retain(|(n, _)| n != ck);
            c.c_attrs.push((ck.to_string(), text));
            return Ok(());
        }
        let kind = match p.props.get(k) {
            Some(spec) => spec.kind,
            None => {
                let mut known: Vec<&str> = p.props.keys().map(|s| s.as_str()).collect();
                known.truncate(30);
                let mut d = Diag::new(
                    &self.src,
                    sp,
                    if known.is_empty() {
                        format!("`{}` has no known properties; `{k}` is written as an attribute unchecked", p.id)
                    } else {
                        format!("`{}` has no property `{k}`; written as an attribute (known: {})", p.id, known.join(", "))
                    },
                );
                d.warning = true;
                self.warnings.push(d);
                PropKind::Attr
            }
        };
        match kind {
            PropKind::Attr => c.set_prop(k, text),
            PropKind::Value => {
                let mut e = Element::new(k);
                e.set_attr("text", &text);
                if let Ok(n) = text.parse::<f64>() {
                    if n != 0.0 {
                        e.set_attr("value", swb_vehicle::fmt_f(n));
                    }
                }
                c.prop_elements.retain(|x| x.name != k);
                c.prop_elements.push(e);
            }
            PropKind::Element => {
                let Value::Str(xml) = v else {
                    return self.err(sp, format!("`{k}` is a structured property; give its XML as a string"));
                };
                let el = swb_xml::parse(xml).map_err(|e| Diag::new(&self.src, sp, format!("bad XML for `{k}`: {e}")))?.root;
                c.prop_elements.retain(|x| x.name != k);
                c.prop_elements.push(el);
            }
        }
        Ok(())
    }

    /// Resolves `name` or `name[index]` to a placed part.
    fn component_ref(&self, base: &Expr) -> PResult<usize> {
        Ok(match &base.kind {
            ExprKind::Ident(n) => match self.names.get(n) {
                Some(Named::One(i)) => *i,
                Some(Named::Many(_)) => return self.err(base.span, format!("`{n}` is a list; use `{n}[index]`")),
                None => return self.err(base.span, format!("no part named `{n}`")),
            },
            ExprKind::Index(b, idx) => {
                let ExprKind::Ident(n) = &b.kind else { return self.err(base.span, "expected a part name") };
                let key = eval(&self.src, &self.env, idx)?.key();
                match self.names.get(n) {
                    Some(Named::Many(m)) => match m.get(&key) {
                        Some(i) => *i,
                        None => return self.err(base.span, format!("no `{n}[{key}]` (have: {})", m.keys().cloned().collect::<Vec<_>>().join(", "))),
                    },
                    Some(Named::One(_)) => return self.err(base.span, format!("`{n}` is a single part, not a list")),
                    None => return self.err(base.span, format!("no part named `{n}`")),
                }
            }
            _ => return self.err(base.span, "expected a part name"),
        })
    }

    /// Resolves `name.node`, `name[i].node`, `name.node[i]`.
    fn endpoint(&self, e: &Expr) -> PResult<(usize, usize)> {
        let (base, raw_node) = match &e.kind {
            ExprKind::Field(b, f) => (b.as_ref(), f.clone()),
            ExprKind::Index(inner, idx) => match &inner.kind {
                ExprKind::Field(b, f) => {
                    let i = eval(&self.src, &self.env, idx)?.key();
                    (b.as_ref(), format!("{f}{i}"))
                }
                _ => return self.err(e.span, "expected `part.node`"),
            },
            _ => return self.err(e.span, "expected `part.node`"),
        };
        let comp = self.component_ref(base)?;
        let pl = &self.placed[comp];
        let want = node_key(&raw_node);
        let exact: Vec<usize> = (0..pl.nodes.len()).filter(|&i| pl.nodes[i].key == want).collect();
        let found = if exact.len() == 1 {
            exact
        } else if exact.is_empty() {
            (0..pl.nodes.len()).filter(|&i| pl.nodes[i].key.starts_with(&want)).collect()
        } else {
            exact
        };
        match found.as_slice() {
            [i] => Ok((comp, *i)),
            [] => {
                let names: Vec<String> = pl.nodes.iter().map(|n| format!("{} ({} {})", n.key, if n.input { "in" } else { "out" }, n.ty.name())).collect();
                self.err(e.span, format!("`{}` has no node `{want}`; nodes: {}", pl.name, names.join(", ")))
            }
            many => {
                let names: Vec<String> =
                    many.iter().map(|&i| format!("{} ({} {})", pl.nodes[i].key, if pl.nodes[i].input { "in" } else { "out" }, pl.nodes[i].ty.name())).collect();
                self.err(e.span, format!("`{want}` is ambiguous on `{}`: {}", pl.name, names.join(", ")))
            }
        }
    }

    fn wire(&mut self, from: &Expr, to: &Expr, span: Span) -> PResult<()> {
        let (ca, na) = self.endpoint(from)?;
        let (cb, nb) = self.endpoint(to)?;
        let (a, b) = (&self.placed[ca], &self.placed[cb]);
        let (x, y) = (&a.nodes[na], &b.nodes[nb]);
        if x.ty != y.ty {
            return self.err(span, format!("cannot wire {} `{}.{}` to {} `{}.{}`", x.ty.name(), a.name, x.key, y.ty.name(), b.name, y.key));
        }
        if x.ty.is_signal() {
            if x.input && y.input {
                return self.err(span, format!("both ends are inputs (`{}.{}`, `{}.{}`)", a.name, x.key, b.name, y.key));
            }
            if !x.input && !y.input {
                return self.err(span, format!("both ends are outputs (`{}.{}`, `{}.{}`)", a.name, x.key, b.name, y.key));
            }
        }
        let comp_a = &self.vehicle.bodies[a.body].components[a.index];
        let comp_b = &self.vehicle.bodies[b.body].components[b.index];
        let link = Link { ty: x.ty.game_id(), a: comp_a.to_vehicle(x.pos), b: comp_b.to_vehicle(y.pos) };
        if matches!(x.ty, NodeType::Power | NodeType::Fluid) {
            // Power and fluid connect by nodes touching face to face, not by links.
            let fa = comp_a.rot.apply(x.face);
            let fb = comp_b.rot.apply(y.face);
            let touching = (0..3).all(|k| link.a[k] + fa[k] == link.b[k]) && (0..3).all(|k| link.b[k] + fb[k] == link.a[k]);
            if touching {
                return Ok(());
            }
            let mut d = Diag::new(
                &self.src,
                span,
                format!(
                    "{} nodes connect by touching: `{}.{}` is at {:?} facing {:?}, `{}.{}` at {:?} facing {:?}; written as a link, which the game may ignore",
                    x.ty.name(), a.name, x.key, link.a, fa, b.name, y.key, link.b, fb
                ),
            );
            d.warning = true;
            self.warnings.push(d);
        }
        if link.a == link.b {
            return self.err(span, "both ends are on the same voxel");
        }
        self.links.push((link, span));
        Ok(())
    }

    fn check_overlaps(&self) -> PResult<()> {
        let mut occ: HashMap<[i32; 3], usize> = HashMap::new();
        for (i, p) in self.placed.iter().enumerate() {
            for v in &p.voxels {
                if let Some(&j) = occ.get(v) {
                    let other = &self.placed[j];
                    let (l, c) = self.src.line_col(other.span.start);
                    return self.err(p.span, format!("`{}` overlaps `{}` (line {l}:{c}) at voxel {:?}", p.name, other.name, v));
                }
                occ.insert(*v, i);
            }
        }
        Ok(())
    }
}
