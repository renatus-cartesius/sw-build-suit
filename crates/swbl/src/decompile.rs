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

/// Orientation of a component as SWBL, telling "no `r`" (`rot default`) from an explicit
/// identity matrix. Advanced wheels default to no `r` in SWBL, so it is the other way round.
pub fn comp_orient_text(c: &swb_vehicle::Component) -> String {
    let wheel = c.part.starts_with("wheel_advanced");
    if c.rot == Rot::IDENTITY {
        return match (c.explicit_rot, wheel) {
            (false, false) => " rot default".into(),
            (true, true) => format!(" rot {}", quote(&c.rot.to_attr())),
            _ => String::new(),
        };
    }
    orient_text(&c.rot)
}

pub fn orient_text(r: &Rot) -> String {
    if !Rot::all().contains(r) {
        return format!(" rot {}", quote(&r.to_attr()));
    }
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
    /// child body index -> multi-body parts whose child halves are on it
    body_parent: HashMap<usize, Vec<CompRef>>,
    /// multi-body parts saved without their child half
    no_child: HashSet<CompRef>,
    /// auto-created child components (skipped)
    child_comps: HashSet<CompRef>,
    child_of: HashMap<CompRef, CompRef>,
    notes: Vec<String>,
}

pub fn decompile(v: &Vehicle, cat: &Catalog, name: &str) -> Decompiled {
    decompile_with_graphs(v, cat, name, false)
}

pub fn decompile_with_graphs(v: &Vehicle, cat: &Catalog, name: &str, graphs: bool) -> Decompiled {
    let mut ctx = Ctx {
        cat,
        v,
        names: HashMap::new(),
        mc_imports: HashMap::new(),
        body_parent: HashMap::new(),
        no_child: HashSet::new(),
        child_comps: HashSet::new(),
        child_of: HashMap::new(),
        notes: vec![],
    };

    // Multi-body structure: find each parent's child component and body.
    let mut by_pos: HashMap<([i32; 3], &str), CompRef> = HashMap::new();
    for (r, c) in v.components() {
        by_pos.insert((c.vp, c.part.as_str()), r);
    }
    // Exact positions first, then the nearest unclaimed child of the right kind
    // (parts redesigned after a vehicle was saved put the child elsewhere).
    let mut pending = vec![];
    for (r, c) in v.components() {
        let Some(ch) = cat.part(&c.part).and_then(|p| p.child.as_ref()) else { continue };
        let at = c.to_vehicle(ch.voxel_location);
        match by_pos.get(&(at, ch.part.as_str())) {
            Some(&cr) if cr.0 != r.0 && !ctx.child_comps.contains(&cr) => {
                ctx.body_parent.entry(cr.0).or_default().push(r);
                ctx.child_comps.insert(cr);
                ctx.child_of.insert(r, cr);
            }
            _ => pending.push((r, at, ch.part.clone())),
        }
    }
    for (r, at, part) in pending {
        let best = v
            .components()
            .filter(|(cr, cc)| cc.part == part && cr.0 != r.0 && !ctx.child_comps.contains(cr))
            .map(|(cr, cc)| (cr, (0..3).map(|k| (cc.vp[k] - at[k]).abs()).sum::<i32>()))
            .filter(|(_, d)| *d <= 4)
            .min_by_key(|(_, d)| *d);
        match best {
            Some((cr, _)) => {
                ctx.body_parent.entry(cr.0).or_default().push(r);
                ctx.child_comps.insert(cr);
                ctx.child_of.insert(r, cr);
            }
            None => {
                ctx.notes.push(format!("{} at {:?}: child part {part} not found; written with `nochild`", v.component(r).part, v.component(r).vp));
                ctx.no_child.insert(r);
            }
        }
    }

    // Names for everything wires or bodies refer to.
    let (links, unresolved) = v.resolve_links(cat);
    let resolved_set: HashSet<([i32; 3], [i32; 3])> =
        links.iter().map(|l| (node_voxel(v, cat, l.a), node_voxel(v, cat, l.b))).collect();
    let mut needed: Vec<CompRef> = vec![];
    for l in &links {
        needed.push(l.a.comp);
        needed.push(l.b.comp);
    }
    needed.extend(ctx.body_parent.values().flatten().copied());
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
            let ext = if graphs { "swmc" } else { "xml" };
            let file = format!("{}_mc{idx}.{ext}", ident_for(name));
            mcs.push((file, if graphs { crate::syntax::graph::source(m) } else { m.to_xml() }));
            ctx.mc_imports.insert(r, alias);
        }
    }

    let mut out = String::new();
    writeln!(out, "// Decompiled from game XML by swb.").unwrap();
    for (i, (file, _)) in mcs.iter().enumerate() {
        writeln!(out, "import {} as mc{}", quote(file), i + 1).unwrap();
    }
    writeln!(out, "\nvehicle {} {{", quote(name)).unwrap();
    if v.components().any(|(_, c)| cat.part(&c.part).is_none()) {
        writeln!(out, "    // Some parts are not in the catalog (removed from the game).").unwrap();
        writeln!(out, "    allow unknown_parts\n").unwrap();
    }
    if lacks_editor_defaults(v, cat) {
        writeln!(out, "    // Some parts lack attributes the editor writes (blade_pitch, hotkey modes): keep the game's defaults.").unwrap();
        writeln!(out, "    allow game_defaults\n").unwrap();
    }
    let overlaps = count_overlaps(v, cat);
    if overlaps > 0 {
        writeln!(out, "    // The source has {overlaps} overlapping voxels (parts whose shape changed since it was saved).").unwrap();
        writeln!(out, "    allow overlaps\n").unwrap();
    }
    // Bodies without a multi-body parent: the main body, then separate `body { }` blocks.
    let free: Vec<usize> = (0..v.bodies.len()).filter(|b| !ctx.body_parent.contains_key(b)).collect();
    let mut emitted: HashSet<usize> = HashSet::new();
    for (k, &b) in free.iter().enumerate() {
        if k == 0 {
            emit_parts(&mut ctx, b, 1, &mut out);
        } else {
            ctx.notes.push(format!("body {} has no multi-body parent; written as a separate `body`", v.bodies[b].unique_id));
            writeln!(out, "\n    body {{").unwrap();
            emit_parts(&mut ctx, b, 2, &mut out);
            writeln!(out, "    }}").unwrap();
        }
        emitted.insert(b);
    }
    // Child bodies, once every parent part has been written.
    let mut pending: Vec<usize> = (0..v.bodies.len()).filter(|b| ctx.body_parent.contains_key(b)).collect();
    while !pending.is_empty() {
        let ready: Vec<usize> = pending.iter().copied().filter(|b| ctx.body_parent[b].iter().all(|p| emitted.contains(&p.0))).collect();
        let batch = if ready.is_empty() {
            ctx.notes.push("circular multi-body structure".into());
            pending.clone()
        } else {
            ready
        };
        for b in batch {
            let parents = ctx.body_parent[&b].clone();
            let names: Vec<String> = parents.iter().map(|p| ctx.names[p].clone()).collect();
            writeln!(out, "\n    on {} {{", names.join(", ")).unwrap();
            for p in &parents {
                emit_child(&ctx, *p, &mut out);
            }
            emit_parts(&mut ctx, b, 2, &mut out);
            writeln!(out, "    }}").unwrap();
            emitted.insert(b);
            pending.retain(|x| *x != b);
        }
    }

    if !links.is_empty() {
        out.push('\n');
    }
    let type_names = ["bool", "number", "power", "fluid", "electric", "composite", "video", "audio", "rope"];
    let raw = |l: &swb_vehicle::Link| {
        let t = type_names.get(l.ty as usize).copied().unwrap_or("bool");
        format!("    link {t} ({}, {}, {}) ({}, {}, {})", l.a[0], l.a[1], l.a[2], l.b[0], l.b[1], l.b[2])
    };
    for l in &links {
        let both_same_dir = {
            let io = |n: swb_vehicle::NodeRef| {
                let c = v.component(n.comp);
                match &c.microcontroller {
                    Some(m) => m.nodes[n.node].input,
                    None => cat.part(&c.part).map(|p| p.nodes[n.node].input).unwrap_or(false),
                }
            };
            l.ty.is_signal() && io(l.a) == io(l.b)
        };
        let (pa, pb) = (node_voxel(v, cat, l.a), node_voxel(v, cat, l.b));
        if both_same_dir || pa == pb {
            writeln!(out, "{}", raw(&swb_vehicle::Link { ty: l.ty.game_id(), a: pa, b: pb })).unwrap();
            continue;
        }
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
    if !unresolved.is_empty() {
        writeln!(out, "    // Links that reach no node (dangling, or from older part versions):").unwrap();
        for l in v.links.iter().filter(|l| !resolved_set.contains(&(l.a, l.b))) {
            writeln!(out, "{}", raw(l)).unwrap();
        }
    }
    out.push_str("}\n");
    Decompiled { source: out, microcontrollers: mcs, notes: ctx.notes }
}

fn emit_child(ctx: &Ctx, parent: CompRef, out: &mut String) {
    let v = ctx.v;
    let Some(&cr) = ctx.child_of.get(&parent) else { return };
    let (c, cc) = (v.component(parent), v.component(cr));
    let paint = paint_of(cc).filter(|p| !p.is_empty()).map(|p| format!(" paint #{p}")).unwrap_or_default();
    let props = props_of(ctx, cc);
    let expected = ctx.cat.part(&c.part).and_then(|p| p.child.as_ref()).map(|ch| c.to_vehicle(ch.voxel_location));
    let mut place = String::new();
    let has_r = |x: &swb_vehicle::Component| x.explicit_rot || x.rot != Rot::IDENTITY;
    if Some(cc.vp) != expected || cc.rot != c.rot || has_r(cc) != has_r(c) {
        let rot = if has_r(cc) { format!("rot {}", quote(&cc.rot.to_attr())) } else { "rot default".into() };
        place = format!(" at ({}, {}, {}) {rot}", cc.vp[0], cc.vp[1], cc.vp[2]);
    }
    if paint.is_empty() && props.is_empty() && place.is_empty() {
        return;
    }
    write!(out, "        child of {}{place}{paint}", ctx.names[&parent]).unwrap();
    if props.is_empty() {
        out.push('\n');
    } else {
        out.push_str(" {\n");
        for (k, val) in props {
            writeln!(out, "            {k} = {val}").unwrap();
        }
        writeln!(out, "        }}").unwrap();
    }
}

fn emit_parts(ctx: &mut Ctx, b: usize, depth: usize, out: &mut String) {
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
            runs.entry((c.part.clone(), comp_orient_text(c), paint_of(c).unwrap())).or_default().push(c.vp);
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
        let nochild = if ctx.no_child.contains(&r) { " nochild" } else { "" };
        write!(out, "{pad}{name}{head} at ({}, {}, {}){}{paint}{nochild}", c.vp[0], c.vp[1], c.vp[2], comp_orient_text(c)).unwrap();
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
    }
}


/// `Some("")` = unpainted, `Some(hex)` = bc == ac, `None` = needs explicit bc/ac.
fn paint_of(c: &Component) -> Option<String> {
    match (c.prop("bc"), c.prop("ac")) {
        (None, None) => Some(String::new()),
        (Some(b), Some(a)) if a == b && !b.is_empty() => {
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
        if structural || kind == Some(PropKind::Attr) {
            out.push((k.clone(), literal(val)));
        } else {
            out.push((format!("o_{k}"), literal(val)));
        }
    }
    for e in &c.prop_elements {
        let is_value = e.children.is_empty() && e.attrs.iter().all(|a| a.name == "text" || a.name == "value");
        let kind = p.and_then(|p| p.props.get(&e.name)).map(|s| s.kind);
        let text = e.attr("text").unwrap_or_default();
        if is_value && kind == Some(PropKind::Value) && *e == crate::compile::value_element(&e.name, &text) {
            out.push((e.name.clone(), literal(&text)));
        } else if kind == Some(PropKind::Element) {
            out.push((e.name.clone(), quote(&e.to_string())));
        } else {
            out.push((format!("e_{}", e.name), quote(&e.to_string())));
        }
    }
    for (k, val) in &c.c_attrs {
        out.push((format!("c_{k}"), literal(val)));
    }
    out
}

/// True when a part lacks an attribute the compiler would otherwise default (see `allow
/// game_defaults`): a propeller's or rotor's `blade_pitch`, or a seat's `hotkey_0`-`hotkey_5`.
fn lacks_editor_defaults(v: &Vehicle, cat: &Catalog) -> bool {
    v.components().any(|(_, c)| {
        let Some(p) = cat.part(&c.part) else { return false };
        let pitch = p.props.contains_key("blade_pitch")
            && p.param("force_emitter_default_pitch").is_some_and(|d| d != 0.0)
            && c.prop("blade_pitch").is_none();
        let hotkeys = p.props.contains_key("hotkey_0") && (0..6).any(|k| c.prop(&format!("hotkey_{k}")).is_none());
        pitch || hotkeys
    })
}

fn count_overlaps(v: &Vehicle, cat: &Catalog) -> usize {
    let mut occ = HashSet::new();
    let mut n = 0;
    for (_, c) in v.components() {
        let local: Vec<[i32; 3]> = match &c.microcontroller {
            Some(m) => (0..m.width).flat_map(|x| (0..m.length).map(move |z| [x, 0, z])).collect(),
            None => match cat.part(&c.part) {
                Some(p) => crate::compile::solid_voxels(p),
                None => vec![[0, 0, 0]],
            },
        };
        for p in local {
            if !occ.insert(c.to_vehicle(p)) {
                n += 1;
            }
        }
    }
    n
}

fn node_voxel(v: &Vehicle, cat: &Catalog, n: swb_vehicle::NodeRef) -> [i32; 3] {
    let c = v.component(n.comp);
    let pos = match &c.microcontroller {
        Some(m) => [m.nodes[n.node].pos[0], 0, m.nodes[n.node].pos[1]],
        None => cat.part(&c.part).map(|p| p.nodes[n.node].pos).unwrap_or_default(),
    };
    c.to_vehicle(pos)
}
