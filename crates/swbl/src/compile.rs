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

/// A value property as the game writes it: `<name text="1.5" value="1.5"/>` (value left out when 0).
pub fn value_element(name: &str, text: &str) -> Element {
    let mut e = Element::new(name);
    e.set_attr("text", text);
    if let Ok(n) = text.trim().parse::<f64>() {
        if n != 0.0 {
            e.set_attr("value", swb_vehicle::fmt_f(n));
        }
    }
    e
}

/// Stand-in for parts missing from the catalog (`allow unknown_parts`): one voxel, no nodes.
fn serde_json_free_unknown() -> swb_catalog::Part {
    swb_catalog::Part {
        id: String::new(),
        title: "unknown part".into(),
        short_description: String::new(),
        description: String::new(),
        category: 0,
        kind: 0,
        mass: 1.0,
        value: 0.0,
        flags: 0,
        tags: vec![],
        voxel_min: [0; 3],
        voxel_max: [0; 3],
        voxel_physics_min: [0; 3],
        voxel_physics_max: [0; 3],
        voxels: vec![],
        surfaces: vec![],
        buoyancy_surfaces: vec![],
        nodes: vec![],
        child: None,
        attrs: Default::default(),
        vectors: Default::default(),
        props: Default::default(),
    }
}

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
    let s = s.trim_matches('_').to_string();
    // Must be an identifier: `seat.1` would not parse.
    if s.is_empty() {
        "node".into()
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n{s}")
    } else {
        s
    }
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

/// Part-space voxels that occupy space (voxel flag bit 1); others are attachment slots.
pub fn solid_voxels(p: &swb_catalog::Part) -> Vec<[i32; 3]> {
    let v: Vec<[i32; 3]> = p.voxels.iter().filter(|v| v.flags & 1 != 0).map(|v| v.pos).collect();
    if v.is_empty() { vec![[0, 0, 0]] } else { v }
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
    /// The placed child half.
    child: Option<usize>,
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
    /// Power/fluid wires whose nodes do not touch: checked against pipe networks at the end.
    /// (link index, placed a, node a, placed b, node b, span)
    transfers: Vec<(usize, usize, usize, usize, usize, Span)>,
    body: usize,
    /// Placed index of the multi-body part whose `on` block we are in.
    on_parent: Option<usize>,
    allow_overlaps: bool,
    /// `allow game_defaults`: write no editor defaults; attributes the source leaves out load
    /// with the game's own defaults (decompiled vehicles that lack them).
    game_defaults: bool,
    allow_unknown: bool,
    nochild: bool,
    unknown_part: swb_catalog::Part,
    pub warnings: Vec<Diag>,
}

enum Named {
    One(usize),
    Many(BTreeMap<String, usize>),
}

/// Rotation from `facing` (part +z) and `up` (part +y).
/// Whether a placed part gets an `r` attribute: not with `rot default`, and not for advanced
/// wheels given no orientation (the game never writes `r` for an upright wheel; one with an
/// explicit identity `r` does not appear in game).
pub fn explicit_rot(id: &str, o: &Orient) -> bool {
    if o.default_rot {
        return false;
    }
    let none = o.facing.is_none() && o.up.is_none() && o.raw.is_none();
    !(none && id.starts_with("wheel_advanced"))
}

pub fn orientation(src: &Rc<Source>, env: &Env, o: &Orient, span: Span) -> PResult<Rot> {
    if o.default_rot {
        if o.facing.is_some() || o.up.is_some() || o.raw.is_some() {
            return Err(Diag::new(src, span, "`rot default` stands alone"));
        }
        return Ok(Rot::IDENTITY);
    }
    if let Some((r, sp)) = &o.raw {
        if o.facing.is_some() || o.up.is_some() {
            return Err(Diag::new(src, *sp, "use either `rot` or `facing`/`up`"));
        }
        return Rot::parse(r).ok_or_else(|| Diag::new(src, *sp, "rot needs 9 comma-separated numbers"));
    }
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
            transfers: vec![],
            body: 0,
            on_parent: None,
            allow_overlaps: false,
            game_defaults: false,
            allow_unknown: false,
            nochild: false,
            unknown_part: serde_json_free_unknown(),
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
        self.check_transfers();
        self.vehicle.links = self.links.iter().map(|(l, _)| *l).collect();
        // Bodies emptied by `on a, b` merges are dropped; ids stay 1..n.
        self.vehicle.bodies.retain(|b| !b.components.is_empty());
        for (i, b) in self.vehicle.bodies.iter_mut().enumerate() {
            b.unique_id = i as i64 + 1;
        }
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
            Stmt::Allow(what, sp) => match what.as_str() {
                "overlaps" => self.allow_overlaps = true,
                "unknown_parts" => self.allow_unknown = true,
                "game_defaults" => self.game_defaults = true,
                _ => return self.err(*sp, format!("unknown `allow {what}` (overlaps, unknown_parts, game_defaults)")),
            },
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
                self.part(id, *part_span)?;
                if let Some(p) = self.cat.part(id) {
                    if solid_voxels(p).len() > 1 {
                        return self.err(*part_span, format!("`fill` needs a 1-voxel part; `{id}` has {} voxels", p.voxels.len()));
                    }
                }
                let (a, b) = (ivec(&self.src, &self.env, from)?, ivec(&self.src, &self.env, to)?);
                let rot = orientation(&self.src, &self.env, orient, *part_span)?;
                let span = Span { start: part_span.start, end: to.span.end };
                for x in a[0].min(b[0])..=a[0].max(b[0]) {
                    for y in a[1].min(b[1])..=a[1].max(b[1]) {
                        for z in a[2].min(b[2])..=a[2].max(b[2]) {
                            let i = self.place(id, [x, y, z], rot, paint.clone(), &[], span, None)?;
                            self.set_explicit_rot(i, explicit_rot(id, orient));
                        }
                    }
                }
            }
            Stmt::Loft { axis, axis_span, part, part_span, paint, hollow, skips, sections } => {
                let id = part_alias(part);
                self.part(id, *part_span)?;
                if let Some(p) = self.cat.part(id) {
                    if solid_voxels(p).len() > 1 {
                        return self.err(*part_span, format!("`loft` needs a 1-voxel part; `{id}` has {} voxels", p.voxels.len()));
                    }
                }
                // Section planes: along z the sections are (x, y), along x (z, y), along y (x, z).
                let map: fn(i32, i32, i32) -> [i32; 3] = match axis.as_str() {
                    "z" => |a, b, s| [a, b, s],
                    "x" => |a, b, s| [s, b, a],
                    "y" => |a, b, s| [a, s, b],
                    _ => return self.err(*axis_span, "loft along x, y or z"),
                };
                let mut st = vec![];
                for (pos, shape) in sections {
                    let p = num(&self.src, &self.env, pos)?;
                    if p.fract() != 0.0 {
                        return self.err(pos.span, format!("section position {p} is not on the voxel grid"));
                    }
                    let ExprKind::Call(name, args) = &shape.kind else {
                        return self.err(shape.span, "a loft section is a shape such as `ellipse(w, h)`");
                    };
                    let mut nums = vec![];
                    for a in args {
                        nums.push(num(&self.src, &self.env, a)?);
                    }
                    st.push(crate::shape::section(p as i32, name, &nums).or_else(|e| self.err(shape.span, e))?);
                }
                let wall = match hollow {
                    Some(e) => {
                        let h = num(&self.src, &self.env, e)?;
                        if h < 0.0 || h.fract() != 0.0 {
                            return self.err(e.span, "hollow takes a whole number of voxels");
                        }
                        h as u32
                    }
                    None => 0,
                };
                let first = sections.first().map(|s| s.0.span.start).unwrap_or(part_span.start);
                let span = Span { start: first, end: sections.last().map(|s| s.1.span.end).unwrap_or(part_span.end) };
                let mut voxels: Vec<_> = crate::shape::loft(&st, wall).or_else(|e| self.err(*part_span, e))?.into_iter().collect();
                voxels.sort_by_key(|v| (v.2, v.0, v.1));
                let mut boxes = vec![];
                for (from, to) in skips {
                    let (p, q) = (ivec(&self.src, &self.env, from)?, ivec(&self.src, &self.env, to)?);
                    boxes.push(([p[0].min(q[0]), p[1].min(q[1]), p[2].min(q[2])], [p[0].max(q[0]), p[1].max(q[1]), p[2].max(q[2])]));
                }
                for (a, b, s) in voxels {
                    let v = map(a, b, s);
                    if boxes.iter().any(|(lo, hi)| (0..3).all(|k| v[k] >= lo[k] && v[k] <= hi[k])) {
                        continue;
                    }
                    let i = self.place(id, v, Rot::IDENTITY, paint.clone(), &[], span, None)?;
                    self.set_explicit_rot(i, true);
                }
            }
            Stmt::Place { target, part, part_span, at, orient, paint, props, nochild } => {
                let id = part_alias(part);
                self.part(id, *part_span)?;
                let vp = ivec(&self.src, &self.env, at)?;
                let rot = orientation(&self.src, &self.env, orient, *part_span)?;
                let mut pv = Vec::new();
                for (k, sp, e) in props {
                    pv.push((k.clone(), *sp, eval(&self.src, &self.env, e)?));
                }
                self.nochild = *nochild;
                let r = self.place(id, vp, rot, paint.clone(), &pv, *part_span, None);
                self.nochild = false;
                let idx = r?;
                self.set_explicit_rot(idx, explicit_rot(id, orient));
                if let Some(t) = target {
                    self.name(t, idx)?;
                }
            }
            Stmt::PlaceMc { target, mc, mc_span, at, orient, paint, props } => {
                let Some(m) = self.mcs.get(mc) else {
                    let known: Vec<_> = self.mcs.keys().cloned().collect();
                    return self.err(*mc_span, format!("unknown microcontroller `{mc}` (known: {})", known.join(", ")));
                };
                let m = m.clone();
                let vp = ivec(&self.src, &self.env, at)?;
                let rot = orientation(&self.src, &self.env, orient, *mc_span)?;
                let mut pv = Vec::new();
                for (k, sp, e) in props {
                    pv.push((k.clone(), *sp, eval(&self.src, &self.env, e)?));
                }
                let idx = self.place("microprocessor", vp, rot, paint.clone(), &pv, *mc_span, Some(m))?;
                self.set_explicit_rot(idx, explicit_rot("microprocessor", orient));
                if let Some(t) = target {
                    self.name(t, idx)?;
                }
            }
            Stmt::Wire { from, to, span } => self.wire(from, to, *span)?,
            Stmt::Link { ty, ty_span, a, b } => {
                let t = ["bool", "number", "power", "fluid", "electric", "composite", "video", "audio", "rope"]
                    .iter()
                    .position(|x| x == ty)
                    .ok_or_else(|| Diag::new(&self.src, *ty_span, format!("unknown link type `{ty}`")))?;
                let (pa, pb) = (ivec(&self.src, &self.env, a)?, ivec(&self.src, &self.env, b)?);
                self.links.push((Link { ty: t as i64, a: pa, b: pb }, *ty_span));
            }
            Stmt::On { targets, body } => {
                let mut parents = vec![];
                for t in targets {
                    let idx = self.component_ref(t)?;
                    if self.placed[idx].child_body.is_none() {
                        return self.err(t.span, format!("`{}` is not a multi-body part (pivot, hinge, piston…)", self.placed[idx].name));
                    }
                    parents.push(idx);
                }
                let idx = parents[0];
                let cb = self.placed[idx].child_body.unwrap();
                // Further parents' child halves join this body (several pistons moving one platform).
                for &other in &parents[1..] {
                    let ob = self.placed[other].child_body.unwrap();
                    if ob == cb {
                        continue;
                    }
                    let moved = std::mem::take(&mut self.vehicle.bodies[ob].components);
                    let base = self.vehicle.bodies[cb].components.len();
                    for pl in self.placed.iter_mut().filter(|pl| pl.body == ob) {
                        pl.body = cb;
                        pl.index += base;
                    }
                    for pl in self.placed.iter_mut().filter(|pl| pl.child_body == Some(ob)) {
                        pl.child_body = Some(cb);
                    }
                    self.vehicle.bodies[cb].components.extend(moved);
                }
                let saved = (self.body, self.on_parent);
                self.body = cb;
                self.on_parent = Some(idx);
                let r = self.stmts(body);
                (self.body, self.on_parent) = saved;
                r?;
            }
            Stmt::Body { body } => {
                let uid = self.vehicle.bodies.len() as i64 + 1;
                self.vehicle.bodies.push(Body { unique_id: uid, attrs: vec![], extra: vec![], components: vec![] });
                let saved = (self.body, self.on_parent);
                self.body = self.vehicle.bodies.len() - 1;
                self.on_parent = None;
                let r = self.stmts(body);
                (self.body, self.on_parent) = saved;
                r?;
            }
            Stmt::Child { of, at, orient, paint, props, span } => {
                let parent = match of {
                    Some(e) => self.component_ref(e)?,
                    None => match self.on_parent {
                        Some(p) => p,
                        None => return self.err(*span, "`child` is only valid inside `on part { ... }`, or as `child of part`"),
                    },
                };
                if self.placed[parent].child.is_none() {
                    return self.err(*span, format!("`{}` has no child half", self.placed[parent].name));
                }
                let ch = self.placed[parent].child.expect("multi-body part has a child");
                let (b, i) = (self.placed[ch].body, self.placed[ch].index);
                let mut c = self.vehicle.bodies[b].components[i].clone();
                let part_id = c.part.clone();
                let p = self.cat.part(&part_id).expect("child part in catalog");
                if orient.default_rot {
                    c.rot = swb_vehicle::Rot::IDENTITY;
                    c.explicit_rot = false;
                }
                if at.is_some() || orient.facing.is_some() || orient.up.is_some() || orient.raw.is_some() {
                    // Moved child half (saves made before a part was redesigned).
                    if let Some(e) = at {
                        c.vp = ivec(&self.src, &self.env, e)?;
                    }
                    if orient.facing.is_some() || orient.up.is_some() || orient.raw.is_some() {
                        c.rot = orientation(&self.src, &self.env, orient, *span)?;
                        c.explicit_rot = true;
                    }
                    self.placed[ch].voxels = solid_voxels(p).into_iter().map(|v| c.to_vehicle(v)).collect();
                }
                if let Some(col) = paint {
                    c.props.retain(|(n, _)| n != "bc" && n != "ac");
                    c.props.insert(0, ("ac".into(), col.clone()));
                    c.props.insert(0, ("bc".into(), col.clone()));
                }
                let mut set_here = std::collections::HashSet::new();
                for (k, sp, e) in props {
                    let v = eval(&self.src, &self.env, e)?;
                    let repeat = !set_here.insert(k.clone());
                    self.set_prop(&mut c, p, k, *sp, &v, repeat)?;
                }
                self.vehicle.bodies[b].components[i] = c;
            }
        }
        Ok(())
    }

    /// Sets whether a placed part (and its child half, which follows it) is written with `r`.
    fn set_explicit_rot(&mut self, idx: usize, explicit: bool) {
        for k in [Some(idx), self.placed[idx].child].into_iter().flatten() {
            let (b, i) = (self.placed[k].body, self.placed[k].index);
            let c = &mut self.vehicle.bodies[b].components[i];
            if c.explicit_rot == explicit {
                continue;
            }
            c.explicit_rot = explicit;
            // The footprint follows the effective orientation (wheels differ without `r`).
            if c.microcontroller.is_none() {
                if let Some(p) = self.cat.part(&c.part) {
                    let c = c.clone();
                    self.placed[k].voxels = solid_voxels(p).into_iter().map(|v| c.to_vehicle(v)).collect();
                }
            }
        }
    }

    fn part(&mut self, id: &str, span: Span) -> PResult<()> {
        match self.cat.part(id) {
            Some(p) if p.deprecated() => {
                let msg = format!("`{id}` ({}) is deprecated in the game: it is no longer in the editor and may stop working", p.title);
                if !self.warnings.iter().any(|w| w.msg == msg) {
                    let mut d = Diag::new(&self.src, span, msg);
                    d.warning = true;
                    self.warnings.push(d);
                }
                Ok(())
            }
            Some(_) => Ok(()),
            None if self.allow_unknown => {
                let mut d = Diag::new(&self.src, span, format!("unknown part `{id}` placed as a 1-voxel part without nodes"));
                d.warning = true;
                self.warnings.push(d);
                Ok(())
            }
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
        let unknown = self.unknown_part.clone();
        let p = self.cat.part(id).unwrap_or(&unknown);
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
        // The editor places propellers and rotors with blade pitch 0 and saves `blade_pitch="0"`
        // where the definition's default differs. Without the attribute the game loads
        // `force_emitter_default_pitch` (1 for the aircraft propeller and the main rotors), and
        // since the effective pitch is clamp(blade_pitch + collective, -1, 1), any collective
        // >= 0 then means full pitch.
        if !self.game_defaults && p.props.contains_key("blade_pitch") && p.param("force_emitter_default_pitch").is_some_and(|d| d != 0.0) {
            c.set_prop("blade_pitch", "0");
        }
        // Seat hotkeys: the editor saves `hotkey_N="1"` (push: the output follows the key).
        // Without it the game makes the hotkey a toggle that flips on every press.
        if !self.game_defaults && p.props.contains_key("hotkey_0") {
            for k in 0..6 {
                c.set_prop(&format!("hotkey_{k}"), "1");
            }
        }
        let mut set_here = std::collections::HashSet::new();
        for (k, sp, v) in props {
            let repeat = !set_here.insert(k.clone());
            self.set_prop(&mut c, p, k, *sp, v, repeat)?;
        }
        let (nodes, local_voxels): (Vec<NodeInfo>, Vec<[i32; 3]>) = match &mc {
            Some(m) => (
                mc_node_infos(m),
                (0..m.width).flat_map(|x| (0..m.length).map(move |z| [x, 0, z])).collect(),
            ),
            None => (
                part_node_infos(p),
                solid_voxels(p),
            ),
        };
        c.microcontroller = mc;
        let voxels = local_voxels.iter().map(|v| c.to_vehicle(*v)).collect();
        let body = self.body;
        self.vehicle.bodies[body].components.push(c.clone());
        let index = self.vehicle.bodies[body].components.len() - 1;
        self.placed.push(Placed { child_body: None, child: None, body, index, name: id.to_string(), nodes, voxels, span });
        let me = self.placed.len() - 1;

        // Multi-body parts: the child half goes on a new body.
        if let Some(ch) = p.child.as_ref().filter(|_| !self.nochild) {
            let cp = self.cat.part(&ch.part).ok_or_else(|| Diag::new(&self.src, span, format!("catalog has no child part `{}`", ch.part)))?;
            let cvp = c.to_vehicle(ch.voxel_location);
            let mut cc = Component::new(ch.part.clone(), cvp, rot);
            cc.props.push(("sc".into(), cp.surfaces.len().to_string()));
            let uid = self.vehicle.bodies.len() as i64 + 1;
            self.vehicle.bodies.push(Body { unique_id: uid, attrs: vec![], extra: vec![], components: vec![cc.clone()] });
            let voxels = solid_voxels(cp).into_iter().map(|v| cc.to_vehicle(v)).collect();
            let nodes = part_node_infos(cp);
            let cb = self.vehicle.bodies.len() - 1;
            self.placed[me].child_body = Some(cb);
            self.placed[me].child = Some(self.placed.len());
            self.placed.push(Placed { child_body: None, child: None, body: cb, index: 0, name: format!("{}(child)", ch.part), nodes, voxels, span });
        }
        Ok(me)
    }

    fn set_prop(&mut self, c: &mut Component, p: &swb_catalog::Part, k: &str, sp: Span, v: &Value, repeat: bool) -> PResult<()> {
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
        if let Some(ek) = k.strip_prefix("e_") {
            let Value::Str(xml) = v else { return self.err(sp, format!("`{k}` takes the element's XML as a string")) };
            let el = swb_xml::parse(xml).map_err(|e| Diag::new(&self.src, sp, format!("bad XML for `{k}`: {e}")))?.root;
            if el.name != ek {
                return self.err(sp, format!("`{k}` must hold a <{ek}> element, not <{}>", el.name));
            }
            if !repeat {
                c.prop_elements.retain(|x| x.name != ek);
            }
            c.prop_elements.push(el);
            return Ok(());
        }
        if let Some(ok) = k.strip_prefix("o_") {
            if repeat {
                c.props.push((ok.to_string(), text));
            } else {
                c.set_prop(ok, text);
            }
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
        let kind = match v {
            Value::Str(x) if x.starts_with('<') && kind != PropKind::Attr => PropKind::Element,
            _ => kind,
        };
        match kind {
            // The game repeats some attributes on one element; a repeated key here appends.
            PropKind::Attr if repeat => c.props.push((k.to_string(), text)),
            PropKind::Attr => c.set_prop(k, text),
            PropKind::Value => {
                if !repeat {
                    c.prop_elements.retain(|x| x.name != k);
                }
                c.prop_elements.push(value_element(k, &text));
            }
            PropKind::Element => {
                let Value::Str(xml) = v else {
                    return self.err(sp, format!("`{k}` is a structured property; give its XML as a string"));
                };
                let el = swb_xml::parse(xml).map_err(|e| Diag::new(&self.src, sp, format!("bad XML for `{k}`: {e}")))?.root;
                if !repeat {
                    c.prop_elements.retain(|x| x.name != k);
                }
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
            let fa = comp_a.effective_rot().apply(x.face);
            let fb = comp_b.effective_rot().apply(y.face);
            let touching = (0..3).all(|k| link.a[k] + fa[k] == link.b[k]) && (0..3).all(|k| link.b[k] + fb[k] == link.a[k]);
            if touching {
                return Ok(());
            }
            // Maybe joined through pipes placed anywhere in the vehicle: decided at the end.
            if link.a != link.b {
                self.transfers.push((self.links.len(), ca, na, cb, nb, span));
            }
        }
        if link.a == link.b {
            return self.err(span, "both ends are on the same voxel");
        }
        self.links.push((link, span));
        Ok(())
    }

    /// Power/fluid wires whose nodes do not touch are satisfied when the nodes share a pipe
    /// network (see [`crate::pipes`]); their link is kept, as game files do. Otherwise warned.
    /// Also warns about networks that join power and fluid nodes.
    fn check_transfers(&mut self) {
        let nets = crate::pipes::networks(&self.vehicle, self.cat);
        for &(li, ca, na, cb, nb, span) in &self.transfers {
            let (a, b) = (&self.placed[ca], &self.placed[cb]);
            let (x, y) = (&a.nodes[na], &b.nodes[nb]);
            let comp_a = &self.vehicle.bodies[a.body].components[a.index];
            let comp_b = &self.vehicle.bodies[b.body].components[b.index];
            // Node indices in NodeInfo follow the catalog's node order.
            let ea = nets.node_end((a.body, a.index), na);
            let eb = nets.node_end((b.body, b.index), nb);
            if let (Some(ea), Some(eb)) = (ea, eb) {
                if nets.joined(ea, eb) {
                    continue;
                }
            }
            let link = &self.links[li].0;
            let mut d = Diag::new(
                &self.src,
                span,
                format!(
                    "{} `{}.{}` (at {:?} facing {:?}) and `{}.{}` (at {:?} facing {:?}) neither touch nor share a pipe network; written as a link, which the game may ignore",
                    x.ty.name(), a.name, x.key, link.a, comp_a.effective_rot().apply(x.face), b.name, y.key, link.b, comp_b.effective_rot().apply(y.face)
                ),
            );
            d.warning = true;
            self.warnings.push(d);
        }
        if self.transfers.is_empty() {
            return;
        }
        for (_, ends) in nets.groups() {
            let power = ends.iter().any(|&i| nets.ends[i].kind == 1);
            let fluid = ends.iter().any(|&i| nets.ends[i].kind == 2);
            if power && fluid {
                let c = nets.ends[ends[0]].comp;
                if let Some(pl) = self.placed.iter().find(|p| (p.body, p.index) == c) {
                    let mut d = Diag::new(&self.src, pl.span, format!("a pipe network at `{}` joins power and fluid nodes", pl.name));
                    d.warning = true;
                    self.warnings.push(d);
                }
            }
        }
    }

    fn check_overlaps(&mut self) -> PResult<()> {
        let mut occ: HashMap<[i32; 3], usize> = HashMap::new();
        let mut n = 0;
        let mut pairs: Vec<String> = vec![];
        for (i, p) in self.placed.iter().enumerate() {
            for v in &p.voxels {
                if let Some(&j) = occ.get(v) {
                    let other = &self.placed[j];
                    let (l, c) = self.src.line_col(other.span.start);
                    let mut d = Diag::new(&self.src, p.span, format!("`{}` overlaps `{}` (line {l}:{c}) at voxel {:?}", p.name, other.name, v));
                    if !self.allow_overlaps {
                        return Err(d);
                    }
                    n += 1;
                    let (l2, c2) = self.src.line_col(p.span.start);
                    let pair = format!("`{}` (line {l2}:{c2}) / `{}` (line {l}:{c})", p.name, other.name);
                    if !pairs.contains(&pair) {
                        pairs.push(pair);
                    }
                    if n <= 3 {
                        d.warning = true;
                        self.warnings.push(d);
                    }
                }
                occ.insert(*v, i);
            }
        }
        if n > 3 {
            let mut d = Diag::new(&self.src, Span::default(), format!("{n} overlapping voxels in all, between: {}", pairs.join(", ")));
            d.warning = true;
            self.warnings.push(d);
        }
        Ok(())
    }
}
