//! Low-level SWBL for editor graphs, including cycles, unnamed pins and unknown blocks.
use super::{PResult, Parser, Tok};
use crate::decompile::quote;
use std::collections::HashSet;
use std::fmt::Write;
use swb_catalog::NodeType;
use swb_vehicle::{McComp, McNode, Microcontroller};
use swb_xml::Element;

fn fields(out: &mut String, e: &Element, depth: usize) {
    let pad = "    ".repeat(depth);
    for a in &e.attrs {
        writeln!(
            out,
            "{pad}attr {} = {}",
            quote(&a.name),
            quote(&e.attr(&a.name).unwrap())
        )
        .unwrap();
    }
    for child in e.elements() {
        let wire = child.name.starts_with("in")
            && child
                .attrs
                .iter()
                .all(|a| matches!(a.name.as_str(), "component_id" | "node_index"))
            && child.elements().next().is_none();
        if let Some(id) = child.attr_i64("component_id").filter(|_| wire) {
            write!(out, "{pad}pin {} from {id}", quote(&child.name)).unwrap();
            if let Some(idx) = child.attr_i64("node_index") {
                write!(out, " output {idx}").unwrap();
            }
            out.push('\n');
        } else {
            write!(out, "{pad}field {} {{", quote(&child.name)).unwrap();
            if !child.attrs.is_empty() || child.elements().next().is_some() {
                out.push('\n');
                fields(out, child, depth + 1);
                out.push_str(&pad);
            }
            out.push_str("}\n");
        }
    }
}

/// Write one editable, standalone SWBL graph. IDs are local to the controller.
pub fn source(m: &Microcontroller) -> String {
    let mut out = format!(
        "graph {} ({} x {}) {{\n    description {}\n",
        quote(&m.name),
        m.width,
        m.length,
        quote(&m.description)
    );
    for (k, v) in &m.attrs {
        writeln!(out, "    attr {} = {}", quote(k), quote(v)).unwrap();
    }
    for n in &m.nodes {
        writeln!(
            out,
            "    {} {} {} {} at ({}, {}) bridge {} {}",
            if n.input { "in" } else { "out" },
            n.ty.name(),
            n.id,
            quote(&n.label),
            n.pos[0],
            n.pos[1],
            n.component_id,
            quote(&n.description)
        )
        .unwrap();
    }
    for e in [&m.data, &m.groups] {
        writeln!(out, "    {} {{", e.name).unwrap();
        fields(&mut out, e, 2);
        out.push_str("    }\n");
    }
    for (kind, blocks) in [("block", &m.components), ("bridge", &m.bridges)] {
        for c in blocks {
            writeln!(out, "    {kind} {} type {} {{", c.id(), c.ty).unwrap();
            let mut obj = c.object.clone();
            obj.attrs.retain(|a| a.name != "id");
            fields(&mut out, &obj, 2);
            out.push_str("    }\n");
        }
    }
    out.push_str("}\n");
    out
}

impl Parser {
    fn graph_int(&mut self) -> PResult<i64> {
        match self.peek().clone() {
            Tok::Num(n) if (0.0..=u32::MAX as f64).contains(&n) && n.fract() == 0.0 => {
                self.bump();
                Ok(n as i64)
            }
            _ => self.err("expected a nonnegative integer"),
        }
    }
    fn graph_key(&mut self) -> PResult<String> {
        let k = self.string()?.0;
        if k.is_empty()
            || !k
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            return self.err("invalid graph field name");
        }
        Ok(k)
    }
    fn graph_fields(&mut self, e: &mut Element, depth: u8) -> PResult<()> {
        if depth > 64 {
            return self.err("graph fields nested too deeply");
        }
        self.expect_sym("{")?;
        while !self.eat_sym("}") {
            if self.eat_kw("attr") {
                let k = self.graph_key()?;
                if e.attr(&k).is_some() {
                    return self.err("duplicate graph attribute");
                }
                self.expect_sym("=")?;
                e.set_attr(&k, self.string()?.0);
            } else if self.eat_kw("pin") {
                let mut pin = Element::new(&self.graph_key()?);
                self.expect_kw("from")?;
                pin.set_attr("component_id", self.graph_int()?.to_string());
                if self.eat_kw("output") {
                    pin.set_attr("node_index", self.graph_int()?.to_string());
                }
                e.push(pin);
            } else {
                self.expect_kw("field")?;
                let mut child = Element::new(&self.graph_key()?);
                self.graph_fields(&mut child, depth + 1)?;
                e.push(child);
            }
        }
        Ok(())
    }
    pub(super) fn graph(&mut self) -> PResult<Microcontroller> {
        let name = self.string()?.0;
        self.expect_sym("(")?;
        let w = self.graph_int()?;
        self.expect_kw("x")?;
        let h = self.graph_int()?;
        self.expect_sym(")")?;
        if !(1..=6).contains(&w) || !(1..=6).contains(&h) {
            return self.err("graph size must be 1..6 x 1..6");
        }
        let mut m = Microcontroller::new(&name, w as i32, h as i32);
        let mut ids = HashSet::new();
        self.expect_sym("{")?;
        while !self.eat_sym("}") {
            let kind = self.ident()?.0;
            match kind.as_str() {
                "description" => m.description = self.string()?.0,
                "attr" => {
                    let key = self.graph_key()?;
                    if matches!(key.as_str(), "name" | "width" | "length" | "description") {
                        return self.err("reserved graph attribute");
                    }
                    self.expect_sym("=")?;
                    m.attrs.push((key, self.string()?.0));
                }
                "data" | "groups" => {
                    let mut e = Element::new(&kind);
                    self.graph_fields(&mut e, 0)?;
                    if kind == "data" {
                        m.data = e
                    } else {
                        m.groups = e
                    }
                }
                "in" | "out" => {
                    let ty = self.ident()?.0;
                    let Some(ty) = (0..=8)
                        .filter_map(NodeType::from_game)
                        .find(|t| t.name() == ty)
                    else {
                        return self.err("unknown graph port type");
                    };
                    let id = self.graph_int()?;
                    let label = self.string()?.0;
                    self.expect_kw("at")?;
                    self.expect_sym("(")?;
                    let x = self.graph_int()?;
                    self.expect_sym(",")?;
                    let z = self.graph_int()?;
                    self.expect_sym(")")?;
                    if x >= w || z >= h {
                        return self.err("graph port outside controller");
                    }
                    self.expect_kw("bridge")?;
                    let component_id = self.graph_int()?;
                    let description = self.string()?.0;
                    m.nodes.push(McNode {
                        id,
                        component_id,
                        label,
                        input: kind == "in",
                        ty,
                        description,
                        pos: [x as i32, z as i32],
                    });
                }
                "block" | "bridge" => {
                    let id = self.graph_int()?;
                    if !ids.insert(id) {
                        return self.err(format!("duplicate graph component {id}"));
                    }
                    self.expect_kw("type")?;
                    let ty = self.graph_int()?;
                    let mut object = Element::new("object");
                    object.set_attr("id", id.to_string());
                    self.graph_fields(&mut object, 0)?;
                    let blocks = if kind == "bridge" {
                        &mut m.bridges
                    } else {
                        &mut m.components
                    };
                    blocks.push(McComp { ty, object });
                }
                _ => return self.err(format!("unknown graph statement {kind}")),
            }
        }
        for n in &m.nodes {
            if !m.bridges.iter().any(|b| b.id() == n.component_id) {
                return self.err(format!("missing bridge {}", n.component_id));
            }
        }
        for c in m.components.iter().chain(&m.bridges) {
            for pin in c.inputs() {
                if !ids.contains(&pin.component_id) {
                    return self.err(format!("unknown graph component {}", pin.component_id));
                }
            }
        }
        Ok(m)
    }
}
