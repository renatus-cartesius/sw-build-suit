//! Vehicle files: components on bodies, logic links between node voxels.

use crate::mc::Microcontroller;
use crate::rot::Rot;
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use swb_catalog::{Catalog, NodeType};
use swb_xml::{Document, Element};

pub const DEFAULT_PART: &str = "01_block";

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// Catalog id (`d` attribute; absent means `01_block`).
    pub part: String,
    pub rot: Rot,
    /// False when the file left out `r` (identity); kept for exact round trips.
    pub explicit_rot: bool,
    /// Voxel position of the part origin, vehicle space.
    pub vp: [i32; 3],
    /// Extra `<c>` attributes (e.g. `t`), raw.
    pub c_attrs: Vec<(String, String)>,
    /// Properties: every `<o>` attribute except `r`, decoded, in file order.
    pub props: Vec<(String, String)>,
    /// Property child elements of `<o>` (everything but `vp`, `logic_slots`, `microprocessor_definition`).
    pub prop_elements: Vec<Element>,
    /// `<logic_slots>`, kept as is (editor wiring state and stored values).
    pub logic_slots: Option<Element>,
    pub microcontroller: Option<Microcontroller>,
}

impl Component {
    pub fn new(part: impl Into<String>, vp: [i32; 3], rot: Rot) -> Self {
        Component {
            part: part.into(),
            rot,
            explicit_rot: true,
            vp,
            c_attrs: vec![],
            props: vec![],
            prop_elements: vec![],
            logic_slots: None,
            microcontroller: None,
        }
    }

    pub fn prop(&self, k: &str) -> Option<&str> {
        self.props.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    pub fn set_prop(&mut self, k: &str, v: impl Into<String>) {
        let v = v.into();
        match self.props.iter_mut().find(|(n, _)| n == k) {
            Some(p) => p.1 = v,
            None => self.props.push((k.to_string(), v)),
        }
    }

    pub fn prop_element(&self, name: &str) -> Option<&Element> {
        self.prop_elements.iter().find(|e| e.name == name)
    }

    /// The transform from part space to vehicle space. Usually `rot`; but an advanced wheel saved
    /// without `r` has the game's default wheel orientation, part (x, y, z) -> (-y, -z, x), and a
    /// mirrored one (`t="2"`, right-hand wheels) also flips x. Found from the game's own links:
    /// with it 154 links reach wheel steering and brake nodes, with the identity 3.
    pub fn effective_rot(&self) -> Rot {
        if !self.explicit_rot && self.rot == Rot::IDENTITY && self.part.starts_with("wheel_advanced") {
            let mirror = self.c_attrs.iter().any(|(k, v)| k == "t" && v == "2");
            let sx = if mirror { -1 } else { 1 };
            return Rot([[0, -sx, 0], [0, 0, -1], [1, 0, 0]]);
        }
        self.rot
    }

    /// Vehicle-space voxel of a part-space voxel.
    pub fn to_vehicle(&self, p: [i32; 3]) -> [i32; 3] {
        let r = self.effective_rot().apply(p);
        [self.vp[0] + r[0], self.vp[1] + r[1], self.vp[2] + r[2]]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub unique_id: i64,
    pub attrs: Vec<(String, String)>,
    /// Other body elements (e.g. `initial_local_transform`), kept.
    pub extra: Vec<Element>,
    pub components: Vec<Component>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Link {
    /// Node type id as in the file (`type` attribute, 0 when absent).
    pub ty: i64,
    pub a: [i32; 3],
    pub b: [i32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vehicle {
    /// `<vehicle>` attributes in file order (`data_version`, `bodies_id`, `is_static`…).
    pub root_attrs: Vec<(String, String)>,
    pub editor_placement_offset: Option<Element>,
    pub authors: Element,
    pub bodies: Vec<Body>,
    pub links: Vec<Link>,
    /// Unknown top-level elements, kept.
    pub extra: Vec<Element>,
}

impl Default for Vehicle {
    fn default() -> Self {
        Vehicle {
            root_attrs: vec![("data_version".into(), "3".into()), ("bodies_id".into(), "0".into())],
            editor_placement_offset: None,
            authors: Element::new("authors"),
            bodies: vec![],
            links: vec![],
            extra: vec![],
        }
    }
}

/// A component address: body index, component index.
pub type CompRef = (usize, usize);

/// A resolved logic link endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeRef {
    pub comp: CompRef,
    pub node: usize,
}

#[derive(Debug, Clone)]
pub struct ResolvedLink {
    pub ty: NodeType,
    pub a: NodeRef,
    pub b: NodeRef,
}

fn ivec(e: Option<&Element>) -> [i32; 3] {
    let f = |k| e.and_then(|e| e.attr_f64(k)).unwrap_or(0.0).round() as i32;
    [f("x"), f("y"), f("z")]
}

fn vec_el(name: &str, v: [i32; 3]) -> Element {
    let mut e = Element::new(name);
    for (k, x) in ["x", "y", "z"].iter().zip(v) {
        if x != 0 {
            e.set_attr(k, x.to_string());
        }
    }
    e
}

fn attrs_of(e: &Element, skip: &[&str]) -> Vec<(String, String)> {
    e.attrs.iter().filter(|a| !skip.contains(&a.name.as_str())).map(|a| (a.name.clone(), swb_xml::unescape(&a.raw))).collect()
}

impl Vehicle {
    pub fn parse(text: &str) -> Result<Vehicle> {
        let doc = swb_xml::parse(text)?;
        Self::from_doc(&doc)
    }

    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Vehicle> {
        let p = path.as_ref();
        let bytes = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        Self::parse(&String::from_utf8_lossy(&bytes)).with_context(|| format!("parsing {}", p.display()))
    }

    pub fn from_doc(doc: &Document) -> Result<Vehicle> {
        let root = &doc.root;
        if root.name != "vehicle" {
            bail!("root element is <{}>, not <vehicle>", root.name);
        }
        let mut v = Vehicle {
            root_attrs: attrs_of(root, &[]),
            ..Default::default()
        };
        for e in root.elements() {
            match e.name.as_str() {
                "editor_placement_offset" => v.editor_placement_offset = Some(e.clone()),
                "authors" => v.authors = e.clone(),
                "bodies" => {
                    for b in e.children_named("body") {
                        let mut body = Body {
                            unique_id: b.attr_i64("unique_id").unwrap_or(0),
                            attrs: attrs_of(b, &["unique_id"]),
                            extra: vec![],
                            components: vec![],
                        };
                        for e in b.elements() {
                            if e.name == "components" {
                                for c in e.children_named("c") {
                                    body.components.push(read_component(c)?);
                                }
                            } else {
                                body.extra.push(e.clone());
                            }
                        }
                        v.bodies.push(body);
                    }
                }
                "logic_node_links" => {
                    for l in e.children_named("logic_node_link") {
                        v.links.push(Link {
                            ty: l.attr_i64("type").unwrap_or(0),
                            a: ivec(l.child("voxel_pos_0")),
                            b: ivec(l.child("voxel_pos_1")),
                        });
                    }
                }
                _ => v.extra.push(e.clone()),
            }
        }
        Ok(v)
    }

    pub fn to_doc(&self) -> Document {
        let mut root = Element::new("vehicle");
        for (k, v) in &self.root_attrs {
            root.push_attr(k, v);
        }
        let max_id = self.bodies.iter().map(|b| b.unique_id).max().unwrap_or(0);
        if self.attr("bodies_id").and_then(|b| b.parse::<i64>().ok()).is_none_or(|b| b < max_id) {
            root.set_attr("bodies_id", max_id.to_string());
        }
        if let Some(e) = &self.editor_placement_offset {
            root.push(e.clone());
        }
        root.push(self.authors.clone());
        let mut bodies = Element::new("bodies");
        bodies.self_closing = false;
        for b in &self.bodies {
            let mut be = Element::new("body");
            be.set_attr("unique_id", b.unique_id.to_string());
            for (k, v) in &b.attrs {
                be.push_attr(k, v);
            }
            for e in &b.extra {
                be.push(e.clone());
            }
            let mut cs = Element::new("components");
            for c in &b.components {
                cs.push(write_component(c));
            }
            be.push(cs);
            bodies.push(be);
        }
        root.push(bodies);
        let mut links = Element::new("logic_node_links");
        for l in &self.links {
            let mut le = Element::new("logic_node_link");
            if l.ty != 0 {
                le.set_attr("type", l.ty.to_string());
            }
            le.push(vec_el("voxel_pos_0", l.a));
            le.push(vec_el("voxel_pos_1", l.b));
            links.push(le);
        }
        root.push(links);
        for e in &self.extra {
            root.push(e.clone());
        }
        Document::new(root)
    }

    pub fn attr(&self, k: &str) -> Option<&str> {
        self.root_attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, k: &str, v: impl Into<String>) {
        let v = v.into();
        match self.root_attrs.iter_mut().find(|(n, _)| n == k) {
            Some(p) => p.1 = v,
            None => self.root_attrs.push((k.into(), v)),
        }
    }

    pub fn to_xml(&self) -> String {
        self.to_doc().to_string()
    }

    pub fn components(&self) -> impl Iterator<Item = (CompRef, &Component)> {
        self.bodies.iter().enumerate().flat_map(|(bi, b)| b.components.iter().enumerate().map(move |(ci, c)| ((bi, ci), c)))
    }

    pub fn component(&self, r: CompRef) -> &Component {
        &self.bodies[r.0].components[r.1]
    }

    pub fn component_count(&self) -> usize {
        self.bodies.iter().map(|b| b.components.len()).sum()
    }

    /// Vehicle-space voxel of every logic node: (voxel) -> endpoints there.
    pub fn node_index(&self, cat: &Catalog) -> HashMap<[i32; 3], Vec<(NodeRef, NodeType)>> {
        let mut m: HashMap<[i32; 3], Vec<(NodeRef, NodeType)>> = HashMap::new();
        for (cr, c) in self.components() {
            let nodes: Vec<(String, NodeType, [i32; 3])> = if let Some(mc) = &c.microcontroller {
                mc.nodes.iter().map(|n| (n.label.clone(), n.ty, [n.pos[0], 0, n.pos[1]])).collect()
            } else if let Some(p) = cat.part(&c.part) {
                p.nodes.iter().map(|n| (n.label.clone(), n.ty, n.pos)).collect()
            } else {
                continue;
            };
            for (i, (_, ty, pos)) in nodes.into_iter().enumerate() {
                m.entry(c.to_vehicle(pos)).or_default().push((NodeRef { comp: cr, node: i }, ty));
            }
        }
        m
    }

    /// Resolves links to component nodes; returns links and human-readable problems.
    pub fn resolve_links(&self, cat: &Catalog) -> (Vec<ResolvedLink>, Vec<String>) {
        let idx = self.node_index(cat);
        let mut out = Vec::new();
        let mut problems = Vec::new();
        for (i, l) in self.links.iter().enumerate() {
            let Some(ty) = NodeType::from_game(l.ty) else {
                problems.push(format!("link {i}: unknown type {}", l.ty));
                continue;
            };
            let find = |p: [i32; 3]| idx.get(&p).and_then(|v| v.iter().find(|(_, t)| *t == ty).map(|(n, _)| *n));
            match (find(l.a), find(l.b)) {
                (Some(a), Some(b)) => out.push(ResolvedLink { ty, a, b }),
                (a, b) => problems.push(format!(
                    "link {i} ({}): no {} node at {}",
                    ty.name(),
                    ty.name(),
                    [(a.is_none(), l.a), (b.is_none(), l.b)].iter().filter(|x| x.0).map(|x| format!("{:?}", x.1)).collect::<Vec<_>>().join(" and ")
                )),
            }
        }
        (out, problems)
    }
}

fn read_component(c: &Element) -> Result<Component> {
    let part = c.attr("d").unwrap_or_else(|| DEFAULT_PART.to_string());
    let o = c.child("o").with_context(|| format!("component {part} has no <o>"))?;
    let rot = match o.attr_raw("r") {
        Some(r) => Rot::parse(r).with_context(|| format!("bad rotation `{r}`"))?,
        None => Rot::IDENTITY,
    };
    let mut comp = Component::new(part, ivec(o.child("vp")), rot);
    comp.explicit_rot = o.attr_raw("r").is_some();
    comp.c_attrs = attrs_of(c, &["d"]);
    comp.props = attrs_of(o, &["r"]);
    for e in o.elements() {
        match e.name.as_str() {
            "vp" => {}
            "logic_slots" => comp.logic_slots = Some(e.clone()),
            "microprocessor_definition" => comp.microcontroller = Some(Microcontroller::from_element(e)?),
            _ => comp.prop_elements.push(e.clone()),
        }
    }
    Ok(comp)
}

fn write_component(c: &Component) -> Element {
    let mut ce = Element::new("c");
    if c.part != DEFAULT_PART {
        ce.set_attr("d", &c.part);
    }
    for (k, v) in &c.c_attrs {
        ce.push_attr(k, v);
    }
    let mut o = Element::new("o");
    if c.explicit_rot || c.rot != Rot::IDENTITY {
        o.set_attr("r", c.rot.to_attr());
    }
    for (k, v) in &c.props {
        o.push_attr(k, v);
    }
    if let Some(mc) = &c.microcontroller {
        o.push(mc.to_element());
    }
    o.push(vec_el("vp", c.vp));
    if let Some(ls) = &c.logic_slots {
        o.push(ls.clone());
    }
    for e in &c.prop_elements {
        o.push(e.clone());
    }
    o.self_closing = o.children.is_empty();
    ce.push(o);
    ce
}

/// Formats a float the way the game does: no trailing zeros, no exponent.
pub fn fmt_f(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    let s = format!("{x:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
