//! Learns each part's editor properties from saved vehicles.

use crate::Vehicle;
use std::collections::{BTreeMap, HashMap};
use swb_catalog::{Catalog, PropKind, PropSpec};

/// Attributes that are structural, not properties.
const STRUCTURAL: &[&str] = &["sc", "bc", "ac", "bc2", "bc3", "ac2", "ac3", "gc", "gca"];

#[derive(Default)]
struct Tally {
    kind: Option<PropKind>,
    values: HashMap<String, u32>,
    seen: u32,
}

/// Merges property specs learned from `vehicles` into the catalog. Returns how many parts gained props.
pub fn learn_props(cat: &mut Catalog, vehicles: &[Vehicle]) -> usize {
    let mut t: BTreeMap<String, BTreeMap<String, Tally>> = BTreeMap::new();
    for v in vehicles {
        for (_, c) in v.components() {
            if c.microcontroller.is_some() {
                continue;
            }
            let part = t.entry(c.part.clone()).or_default();
            let mut seen_here = std::collections::HashSet::new();
            for (k, val) in &c.props {
                if STRUCTURAL.contains(&k.as_str()) || !seen_here.insert(k.clone()) {
                    continue;
                }
                let e = part.entry(k.clone()).or_default();
                e.kind = Some(PropKind::Attr);
                *e.values.entry(val.clone()).or_default() += 1;
                e.seen += 1;
            }
            for el in &c.prop_elements {
                if !seen_here.insert(el.name.clone()) {
                    continue;
                }
                let is_value = el.children.is_empty() && el.attrs.iter().all(|a| a.name == "text" || a.name == "value");
                let e = part.entry(el.name.clone()).or_default();
                if is_value {
                    e.kind.get_or_insert(PropKind::Value);
                    *e.values.entry(el.attr("text").unwrap_or_default()).or_default() += 1;
                } else {
                    e.kind = Some(PropKind::Element);
                    *e.values.entry(el.to_string()).or_default() += 1;
                }
                e.seen += 1;
            }
        }
    }
    let mut n = 0;
    for (part, props) in t {
        let Some(p) = cat.parts.get_mut(&part) else { continue };
        if !props.is_empty() {
            n += 1;
        }
        for (name, tally) in props {
            let kind = tally.kind.unwrap_or(PropKind::Attr);
            let best = tally.values.into_iter().max_by_key(|(v, c)| (*c, std::cmp::Reverse(v.len()))).map(|x| x.0);
            let spec = p.props.entry(name).or_insert(PropSpec { kind, default: None, template: None, seen: 0 });
            spec.kind = kind;
            spec.seen += tally.seen;
            match kind {
                PropKind::Element => spec.template = best,
                _ => spec.default = best,
            }
        }
    }
    n
}
