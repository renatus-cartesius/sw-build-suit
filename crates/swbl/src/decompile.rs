//! Vehicle XML -> SWBL source.
//!
//! Microcontrollers are written next to the source as game XML and imported, so their graphs
//! survive exactly. Editor-only state (`logic_slots`) is dropped.

use crate::compile::{STRUCTURAL, mc_node_infos, part_node_infos};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use swb_catalog::{Catalog, PropKind};
use swb_vehicle::{CompRef, Component, Rot, Vehicle};

pub struct Decompiled {
    pub source: String,
    /// (file name, microcontroller XML) to write next to the source.
    pub microcontrollers: Vec<(String, String)>,
    pub notes: Vec<String>,
}

fn dir_name(v: [i32; 3]) -> String {
    match v {
        [1, 0, 0] => "+x".into(),
        [-1, 0, 0] => "-x".into(),
        [0, 1, 0] => "+y".into(),
        [0, -1, 0] => "-y".into(),
        [0, 0, 1] => "+z".into(),
        [0, 0, -1] => "-z".into(),
        v => format!("({}, {}, {})", v[0], v[1], v[2]),
    }
}

pub fn orient_text(r: &Rot) -> String {
    let f = r.apply([0, 0, 1]);
    let u = r.apply([0, 1, 0]);
    let default_up = if f[1] != 0 { [0, 0, 1] } else { [0, 1, 0] };
    let mut s = String::new();
    if f != [0, 0, 1] {
        write!(s, " facing {}", dir_name(f)).unwrap();
    }
    if u != default_up {
        write!(s, " up {}", dir_name(u)).unwrap();
    }
    s
}

pub fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A literal that compiles back to exactly `v`.
fn literal(v: &str) -> String {
    if let Ok(n) = v.parse::<f64>() {
        if swb_vehicle::fmt_f(n) == v && !v.starts_with('+') {
            return v.to_string();
        }
    }
    quote(v)
}

fn ident_for(part: &str) -> String {
    let mut s: String = part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s = format!("p{s}");
    }
    s
}

struct Ctx<'a> {
    cat: &'a Catalog,
    v: &'a Vehicle,
    names: HashMap<CompRef, String>,
    mc_imports: HashMap<CompRef, String>,
    /// child body index -> parent component
    body_parent: HashMap<usize, CompRef>,
    /// auto-created child components (skipped)
    child_comps: HashSet<CompRef>,
    notes: Vec<String>,
}

pub fn decompile(v: &Vehicle, cat: &Catalog, name: &str) -> Decompiled {
    let mut ctx = Ctx {
        cat,
        v,
        names: HashMap::new(),
        mc_imports: HashMap::new(),
        body_parent: HashMap::new(),
        child_comps: HashSet::new(),
        notes: vec![],
    };

    // Multi-body structure: find each parent's child component and body.
    let mut by_pos: HashMap<([i32; 3], &str), CompRef> = HashMap::new();
    for (r, c) in v.components() {
        by_pos.insert((c.vp, c.part.as_str()), r);
    }
    for (r, c) in v.components() {
        let Some(ch) = cat.part(&c.part).and_then(|p| p.child.as_ref()) else { continue };
        let at = c.to_vehicle(ch.voxel_location);
        match by_pos.get(&(at, ch.part.as_str())) {
            Some(&cr) if cr.0 != r.0 => {
                if v.bodies[cr.0].components.first().map(|_| cr.1) != Some(0) {
                    ctx.notes.push(format!("child {} of {} is not the first part of its body", ch.part, c.part));
                }
                ctx.body_parent.insert(cr.0, r);
                ctx.child_comps.insert(cr);
            }
            _ => ctx.notes.push(format!("{} at {:?}: child part {} not found", c.part, c.vp, ch.part)),
        }
    }

    // Names for everything wires or bodies refer to.
    let (links, unresolved) = v.resolve_links(cat);
    let mut needed: Vec<CompRef> = vec![];
    for l in &links {
        needed.push(l.a.comp);
        needed.push(l.b.comp);
    }
    needed.extend(ctx.body_parent.values().copied());
    let mut counters: HashMap<String, usize> = HashMap::new();
    let mut seen = HashSet::new();
    for r in needed {
        if !seen.insert(r) {
            continue;
        }
        let base = ident_for(&v.component(r).part);
        let n = counters.entry(base.clone()).or_default();
        *n += 1;
        ctx.names.insert(r, format!("{base}_{n}"));
    }

    // Microcontrollers -> XML files.
    let mut mcs = vec![];
    for (r, c) in v.components() {
        if let Some(m) = &c.microcontroller {
            let idx = mcs.len() + 1;
            let alias = format!("mc{idx}");
            let file = format!("{}_mc{idx}.xml", ident_for(name));
            mcs.push((file, m.to_xml()));
            ctx.mc_imports.insert(r, alias);
        }
    }

    let mut out = String::new();
    writeln!(out, "// Decompiled from game XML by swb.").unwrap();
    for (i, (file, _)) in mcs.iter().enumerate() {
        writeln!(out, "import {} as mc{}", quote(file), i + 1).unwrap();
    }
    writeln!(out, "\nvehicle {} {{", quote(name)).unwrap();
    let root = (0..v.bodies.len()).find(|b| !ctx.body_parent.contains_key(b)).unwrap_or(0);
    for b in 0..v.bodies.len() {
        if b != root && !ctx.body_parent.contains_key(&b) {
            ctx.notes.push(format!("body {} has no multi-body parent; its parts are put on the main body", v.bodies[b].unique_id));
        }
    }
    let mut emitted_bodies = HashSet::new();
    let orphan: Vec<usize> = (0..v.bodies.len()).filter(|b| *b != root && !ctx.body_parent.contains_key(b)).collect();
    let mut bodies = vec![root];
    bodies.extend(orphan);
    for b in bodies {
        emit_body(&mut ctx, b, 1, &mut out, &mut emitted_bodies);
    }

    if !links.is_empty() {
        out.push('\n');
    }
    for l in &links {
        let ends = [l.a, l.b].map(|n| {
            let c = v.component(n.comp);
            let infos = match &c.microcontroller {
                Some(m) => mc_node_infos(m),
                None => cat.part(&c.part).map(part_node_infos).unwrap_or_default(),
            };
            let info = &infos[n.node];
            (format!("{}.{}", ctx.names[&n.comp], info.key), info.input)
        });
        // Outputs first for signal wires.
        let (a, b) = if ends[0].1 && !ends[1].1 { (&ends[1].0, &ends[0].0) } else { (&ends[0].0, &ends[1].0) };
        writeln!(out, "    wire {a} -> {b}").unwrap();
    }
    for u in &unresolved {
        writeln!(out, "    // dropped {u}").unwrap();
    }
    out.push_str("}\n");
    Decompiled { source: out, microcontrollers: mcs, notes: ctx.notes }
}

fn emit_body(ctx: &mut Ctx, b: usize, depth: usize, out: &mut String, done: &mut HashSet<usize>) {
    if !done.insert(b) {
        return;
    }
    let pad = "    ".repeat(depth);
    let v = ctx.v;
    // Plain 1-voxel parts without properties: merge into x-runs.
    let mut runs: BTreeMap<(String, String, String), Vec<[i32; 3]>> = BTreeMap::new();
    let mut singles: Vec<CompRef> = vec![];
    for (ci, c) in v.bodies[b].components.iter().enumerate() {
        let r = (b, ci);
        if ctx.child_comps.contains(&r) {
            continue;
        }
        let p = ctx.cat.part(&c.part);
        let plain = !ctx.names.contains_key(&r)
            && c.microcontroller.is_none()
            && c.c_attrs.is_empty()
            && c.prop_elements.is_empty()
            && p.is_some_and(|p| p.voxels.len() <= 1 && p.child.is_none())
            && c.props.iter().all(|(k, val)| (k == "sc" && Some(val.as_str()) == p.map(|p| p.surfaces.len().to_string()).as_deref()) || k == "bc" || k == "ac")
            && paint_of(c).is_some();
        if plain {
            runs.entry((c.part.clone(), orient_text(&c.rot), paint_of(c).unwrap())).or_default().push(c.vp);
        } else {
            singles.push(r);
        }
    }
    for ((part, orient, paint), mut vps) in runs {
        vps.sort_by_key(|p| (p[1], p[2], p[0]));
        let part_txt = if part == "01_block" { "block".to_string() } else { part.clone() };
        let paint_txt = if paint.is_empty() { String::new() } else { format!(" paint #{paint}") };
        let mut i = 0;
        while i < vps.len() {
            let mut j = i;
            while j + 1 < vps.len() && vps[j + 1][1] == vps[i][1] && vps[j + 1][2] == vps[i][2] && vps[j + 1][0] == vps[j][0] + 1 {
                j += 1;
            }
            let (a, z) = (vps[i], vps[j]);
            if i == j {
                writeln!(out, "{pad}{part_txt} at ({}, {}, {}){orient}{paint_txt}", a[0], a[1], a[2]).unwrap();
            } else {
                writeln!(out, "{pad}fill {part_txt} from ({}, {}, {}) to ({}, {}, {}){orient}{paint_txt}", a[0], a[1], a[2], z[0], z[1], z[2]).unwrap();
            }
            i = j + 1;
        }
    }
    for r in singles {
        let c = v.component(r);
        let name = ctx.names.get(&r).map(|n| format!("{n} = ")).unwrap_or_default();
        let head = match ctx.mc_imports.get(&r) {
            Some(alias) => format!("microcontroller {alias}"),
            None => {
                if c.part == "01_block" { "block".into() } else { c.part.clone() }
            }
        };
        let paint = paint_of(c).filter(|p| !p.is_empty()).map(|p| format!(" paint #{p}")).unwrap_or_default();
        write!(out, "{pad}{name}{head} at ({}, {}, {}){}{paint}", c.vp[0], c.vp[1], c.vp[2], orient_text(&c.rot)).unwrap();
        let props = props_of(ctx, c);
        if props.is_empty() {
            out.push('\n');
        } else {
            out.push_str(" {\n");
            for (k, val) in props {
                writeln!(out, "{pad}    {k} = {val}").unwrap();
            }
            writeln!(out, "{pad}}}").unwrap();
        }
        // Parts riding on this part's child body.
        let children: Vec<usize> = ctx.body_parent.iter().filter(|(_, p)| **p == r).map(|(b, _)| *b).collect();
        for cb in children {
            writeln!(out, "{pad}on {} {{", ctx.names[&r]).unwrap();
            emit_body(ctx, cb, depth + 1, out, done);
            writeln!(out, "{pad}}}").unwrap();
        }
    }
}

/// `Some("")` = unpainted, `Some(hex)` = bc == ac, `None` = needs explicit bc/ac.
fn paint_of(c: &Component) -> Option<String> {
    match (c.prop("bc"), c.prop("ac")) {
        (None, None) => Some(String::new()),
        (Some(b), Some(a)) if a == b => {
            let props_order_ok = c.props.iter().position(|(k, _)| k == "bc") < c.props.iter().position(|(k, _)| k == "ac");
            props_order_ok.then(|| b.to_string())
        }
        _ => None,
    }
}

fn props_of(ctx: &Ctx, c: &Component) -> Vec<(String, String)> {
    let p = ctx.cat.part(&c.part);
    let mut out = vec![];
    let painted = paint_of(c).is_some();
    let surfaces = match &c.microcontroller {
        Some(m) => m.surface_count().to_string(),
        None => p.map(|p| p.surfaces.len().to_string()).unwrap_or_default(),
    };
    for (k, val) in &c.props {
        if (k == "bc" || k == "ac") && painted {
            continue;
        }
        if k == "sc" && *val == surfaces {
            continue;
        }
        let structural = STRUCTURAL.contains(&k.as_str());
        let kind = p.and_then(|p| p.props.get(k)).map(|s| s.kind);
        if !structural && kind == Some(PropKind::Value) {
            out.push((k.clone(), quote(val)));
        } else {
            out.push((k.clone(), literal(val)));
        }
    }
    for e in &c.prop_elements {
        let is_value = e.children.is_empty() && e.attrs.iter().all(|a| a.name == "text" || a.name == "value");
        let kind = p.and_then(|p| p.props.get(&e.name)).map(|s| s.kind);
        if is_value && kind == Some(PropKind::Value) {
            out.push((e.name.clone(), literal(&e.attr("text").unwrap_or_default())));
        } else {
            out.push((e.name.clone(), quote(&e.to_string())));
        }
    }
    for (k, val) in &c.c_attrs {
        out.push((format!("c_{k}"), literal(val)));
    }
    out
}
