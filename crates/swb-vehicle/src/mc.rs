//! Microcontrollers: the `<microprocessor_definition>` element, embedded in a vehicle's
//! `microprocessor` component or saved on its own in `data/microprocessors/`.

use anyhow::{Context, Result};
use swb_catalog::NodeType;
use swb_xml::Element;

/// An external port of the microcontroller.
#[derive(Debug, Clone, PartialEq)]
pub struct McNode {
    pub id: i64,
    /// The bridge component inside the graph that this port feeds or reads.
    pub component_id: i64,
    pub label: String,
    pub input: bool,
    pub ty: NodeType,
    pub description: String,
    /// Position on the chip, in chip voxels (x, z).
    pub pos: [i32; 2],
}

/// One graph component. The `<object>` element is kept whole; accessors read it.
#[derive(Debug, Clone, PartialEq)]
pub struct McComp {
    /// Component type (`<c type>`; absent = 0).
    pub ty: i64,
    pub object: Element,
}

/// One wired input of a component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct McInput<'a> {
    /// `in1`…`inN`, or `inc` for the composite pass-through input.
    pub slot: &'a str,
    pub component_id: i64,
    /// Which output of the source component (0-based); absent means 0.
    pub node_index: i64,
}

impl McComp {
    pub fn new(ty: i64, id: i64, pos: [f64; 2]) -> Self {
        let mut o = Element::new("object");
        o.set_attr("id", id.to_string());
        let mut p = Element::new("pos");
        if pos[0] != 0.0 {
            p.set_attr("x", crate::fmt_f(pos[0]));
        }
        if pos[1] != 0.0 {
            p.set_attr("y", crate::fmt_f(pos[1]));
        }
        o.push(p);
        McComp { ty, object: o }
    }

    pub fn id(&self) -> i64 {
        self.object.attr_i64("id").unwrap_or(0)
    }

    pub fn pos(&self) -> [f64; 2] {
        let p = self.object.child("pos");
        [p.and_then(|p| p.attr_f64("x")).unwrap_or(0.0), p.and_then(|p| p.attr_f64("y")).unwrap_or(0.0)]
    }

    /// Wired inputs (unwired `<inN/>` elements are skipped).
    pub fn inputs(&self) -> impl Iterator<Item = McInput<'_>> {
        self.object.elements().filter(|e| e.name.starts_with("in")).filter_map(|e| {
            Some(McInput { slot: &e.name, component_id: e.attr_i64("component_id")?, node_index: e.attr_i64("node_index").unwrap_or(0) })
        })
    }

    pub fn input(&self, slot: &str) -> Option<McInput<'_>> {
        self.inputs().find(|i| i.slot == slot)
    }

    /// A numeric value stored as `<name text=".." value=".."/>` (value absent = 0).
    pub fn value(&self, name: &str) -> Option<f64> {
        let e = self.object.child(name)?;
        Some(e.attr_f64("value").unwrap_or(0.0))
    }

    /// The text form of a value element, as typed in the editor.
    pub fn value_text(&self, name: &str) -> Option<String> {
        self.object.child(name).and_then(|e| e.attr("text"))
    }

    pub fn attr(&self, name: &str) -> Option<String> {
        self.object.attr(name)
    }

    pub fn connect(&mut self, slot: &str, component_id: i64, node_index: i64) {
        let mut e = Element::new(slot);
        e.set_attr("component_id", component_id.to_string());
        if node_index != 0 {
            e.set_attr("node_index", node_index.to_string());
        }
        self.object.set_child(e);
    }

    pub fn set_value(&mut self, name: &str, text: &str) {
        let mut e = Element::new(name);
        e.set_attr("text", text);
        let v: f64 = text.trim().parse().unwrap_or(0.0);
        if v != 0.0 {
            e.set_attr("value", crate::fmt_f(v));
        }
        self.object.set_child(e);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Microcontroller {
    pub name: String,
    pub description: String,
    pub width: i32,
    pub length: i32,
    /// Other `<microprocessor_definition>` attributes (id counters, icon rows `sym0..15`).
    pub attrs: Vec<(String, String)>,
    pub nodes: Vec<McNode>,
    /// `<group><data>`, kept as is.
    pub data: Element,
    pub components: Vec<McComp>,
    /// Bridge components: the inside ends of the external ports.
    pub bridges: Vec<McComp>,
    /// `<groups>`, kept as is.
    pub groups: Element,
}

/// Bridge component type for a port: inputs are even, outputs odd.
pub fn bridge_type(ty: NodeType, input: bool) -> Option<i64> {
    let k = match ty {
        NodeType::Bool => 0,
        NodeType::Number => 1,
        NodeType::Composite => 2,
        NodeType::Video => 3,
        NodeType::Audio => 4,
        _ => return None,
    };
    Some(2 * k + if input { 0 } else { 1 })
}

fn comps(e: Option<&Element>) -> Vec<McComp> {
    let Some(e) = e else { return vec![] };
    e.children_named("c")
        .filter_map(|c| Some(McComp { ty: c.attr_i64("type").unwrap_or(0), object: c.child("object")?.clone() }))
        .collect()
}

fn comps_el(name: &str, cs: &[McComp]) -> Element {
    let mut e = Element::new(name);
    for c in cs {
        let mut ce = Element::new("c");
        if c.ty != 0 {
            ce.set_attr("type", c.ty.to_string());
        }
        ce.push(c.object.clone());
        e.push(ce);
    }
    e
}

/// `<cN …>` copies of the components' objects, numbered in order.
fn states_el(name: &str, cs: &[McComp]) -> Element {
    let mut e = Element::new(name);
    for (i, c) in cs.iter().enumerate() {
        let mut o = c.object.clone();
        o.name = format!("c{i}");
        e.push(o);
    }
    e
}

impl Microcontroller {
    pub fn new(name: &str, width: i32, length: i32) -> Self {
        let mut data = Element::new("data");
        data.push(Element::new("inputs"));
        data.push(Element::new("outputs"));
        Microcontroller {
            name: name.into(),
            description: "No description set.".into(),
            width,
            length,
            attrs: vec![],
            nodes: vec![],
            data,
            components: vec![],
            bridges: vec![],
            groups: Element::new("groups"),
        }
    }

    pub fn from_element(e: &Element) -> Result<Self> {
        let mut nodes = Vec::new();
        if let Some(ns) = e.child("nodes") {
            for n in ns.children_named("n") {
                let node = n.child("node").context("<n> without <node>")?;
                let t = node.attr_i64("type").unwrap_or(0);
                let p = node.child("position");
                nodes.push(McNode {
                    id: n.attr_i64("id").unwrap_or(0),
                    component_id: n.attr_i64("component_id").unwrap_or(0),
                    label: node.attr("label").unwrap_or_default(),
                    input: node.attr_i64("mode").unwrap_or(0) == 1,
                    ty: NodeType::from_game(t).with_context(|| format!("unknown node type {t}"))?,
                    description: node.attr("description").unwrap_or_default(),
                    pos: [
                        p.and_then(|p| p.attr_f64("x")).unwrap_or(0.0) as i32,
                        p.and_then(|p| p.attr_f64("z")).unwrap_or(0.0) as i32,
                    ],
                });
            }
        }
        let g = e.child("group");
        Ok(Microcontroller {
            name: e.attr("name").unwrap_or_default(),
            description: e.attr("description").unwrap_or_default(),
            width: e.attr_i64("width").unwrap_or(1) as i32,
            length: e.attr_i64("length").unwrap_or(1) as i32,
            attrs: e
                .attrs
                .iter()
                .filter(|a| !matches!(a.name.as_str(), "name" | "description" | "width" | "length"))
                .map(|a| (a.name.clone(), swb_xml::unescape(&a.raw)))
                .collect(),
            nodes,
            data: g.and_then(|g| g.child("data")).cloned().unwrap_or_else(|| Element::new("data")),
            components: comps(g.and_then(|g| g.child("components"))),
            bridges: comps(g.and_then(|g| g.child("components_bridge"))),
            groups: g.and_then(|g| g.child("groups")).cloned().unwrap_or_else(|| Element::new("groups")),
        })
    }

    /// Loads a standalone microcontroller file (`data/microprocessors/*.xml`).
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self> {
        Self::parse(&std::fs::read_to_string(path.as_ref())?)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let doc = swb_xml::parse(text)?;
        Self::from_element(&doc.root)
    }

    pub fn to_element(&self) -> Element {
        let mut e = Element::new("microprocessor_definition");
        e.set_attr("name", &self.name);
        e.set_attr("description", &self.description);
        e.set_attr("width", self.width.to_string());
        e.set_attr("length", self.length.to_string());
        for (k, v) in &self.attrs {
            e.set_attr(k, v);
        }
        let mut ns = Element::new("nodes");
        for n in &self.nodes {
            let mut ne = Element::new("n");
            ne.set_attr("id", n.id.to_string());
            ne.set_attr("component_id", n.component_id.to_string());
            let mut node = Element::new("node");
            node.set_attr("label", &n.label);
            if n.input {
                node.set_attr("mode", "1");
            }
            if n.ty.game_id() != 0 {
                node.set_attr("type", n.ty.game_id().to_string());
            }
            node.set_attr("description", &n.description);
            let mut p = Element::new("position");
            if n.pos[0] != 0 {
                p.set_attr("x", n.pos[0].to_string());
            }
            if n.pos[1] != 0 {
                p.set_attr("z", n.pos[1].to_string());
            }
            node.push(p);
            ne.push(node);
            ns.push(ne);
        }
        e.push(ns);
        let mut g = Element::new("group");
        g.push(self.data.clone());
        g.push(comps_el("components", &self.components));
        g.push(comps_el("components_bridge", &self.bridges));
        g.push(self.groups.clone());
        e.push(g);
        e
    }

    /// Standalone file text, as the game saves `data/microprocessors/*.xml`: root
    /// `<microprocessor>`, and the group followed by copies of every component's object
    /// (`<component_states>`, `<component_bridge_states>`, `<group_states>`).
    pub fn to_xml(&self) -> String {
        let mut e = self.to_element();
        e.name = "microprocessor".into();
        if let Some(g) = e.child_mut("group") {
            g.push(states_el("component_states", &self.components));
            g.push(states_el("component_bridge_states", &self.bridges));
            g.push(Element::new("group_states"));
        }
        swb_xml::Document::new(e).to_string()
    }

    pub fn component(&self, id: i64) -> Option<&McComp> {
        self.components.iter().chain(&self.bridges).find(|c| c.id() == id)
    }

    /// `sc` for the microprocessor part: every exposed face of the width x length x 1 box.
    pub fn surface_count(&self) -> i32 {
        2 * self.width * self.length + 2 * (self.width + self.length)
    }
}
