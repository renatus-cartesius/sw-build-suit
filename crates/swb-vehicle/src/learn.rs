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

/// A part's size family: its id without size numbers and size words, so `wheel_advanced_9_sus`
/// and `wheel_advanced_5_sus`, or `motor_large` and `motor_small`, share one.
fn family(id: &str) -> String {
    const SIZES: &[&str] = &["small", "medium", "large", "huge", "xl", "xxl"];
    id.split('_').filter(|t| !t.chars().all(|c| c.is_ascii_digit()) && !SIZES.contains(t)).collect::<Vec<_>>().join("_")
}

/// Gives parts that no saved vehicle uses the properties of their best-known size sibling of the
/// same definition type (the editor offers a family the same properties). Inherited specs have
/// `seen = 0` and no default value (only element templates): nothing saved shows the part's own
/// defaults. Returns how many parts were filled.
pub fn inherit_family_props(cat: &mut Catalog) -> usize {
    let mut best: HashMap<(String, i64), (u32, String)> = HashMap::new();
    for (id, p) in &cat.parts {
        let seen: u32 = p.props.values().map(|s| s.seen).sum();
        if seen == 0 {
            continue;
        }
        let e = best.entry((family(id), p.kind)).or_insert((0, String::new()));
        if seen > e.0 {
            *e = (seen, id.clone());
        }
    }
    let mut n = 0;
    let ids: Vec<String> = cat.parts.keys().cloned().collect();
    for id in ids {
        let p = &cat.parts[&id];
        if !p.props.is_empty() {
            continue;
        }
        let Some((_, from)) = best.get(&(family(&id), p.kind)) else { continue };
        let props: BTreeMap<String, PropSpec> = cat.parts[from].props.iter().map(|(k, s)| (k.clone(), PropSpec { seen: 0, default: None, ..s.clone() })).collect();
        cat.parts.get_mut(&id).unwrap().props = props;
        n += 1;
    }
    n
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
