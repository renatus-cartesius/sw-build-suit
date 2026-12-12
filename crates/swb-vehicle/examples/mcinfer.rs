// Infers each microcontroller component type's port signal kinds from wiring across many files.
use std::collections::{BTreeMap, HashMap};
use swb_catalog::NodeType;
fn main() {
    // Seed kinds for outputs of well-established types (from structure: constants, reads, bridges, gates).
    let mut out_kind: HashMap<i64, NodeType> = HashMap::new();
    for t in [15, 19, 20, 31, 34, 10, 36, 45, 11] { out_kind.insert(t, NodeType::Number); }
    for t in [16, 29, 33, 46, 47] { out_kind.insert(t, NodeType::Bool); }
    let bridge_in = |t: i64| match t { 0 => Some(NodeType::Bool), 2 => Some(NodeType::Number), 4 => Some(NodeType::Composite), 6 => Some(NodeType::Video), 8 => Some(NodeType::Audio), _ => None };
    let mut mcs = vec![];
    for f in std::env::args().skip(1) {
        if let Ok(v) = swb_vehicle::Vehicle::load(&f) {
            for (_, c) in v.components() { if let Some(m) = &c.microcontroller { mcs.push(m.clone()); } }
        }
    }
    // input slot kinds observed: (type, slot) -> counts of source kind
    for _round in 0..4 {
        let mut ins: BTreeMap<(i64, String), BTreeMap<String, usize>> = BTreeMap::new();
        let mut outs: BTreeMap<i64, BTreeMap<String, usize>> = BTreeMap::new();
        for m in &mcs {
            let kind_of = |id: i64, node: i64| -> Option<NodeType> {
                let c = m.component(id)?;
                if m.bridges.iter().any(|b| b.id() == id) { return bridge_in(c.ty); }
                if c.ty == 56 { return Some(if node == 0 { NodeType::Composite } else { NodeType::Video }); }
                if c.ty == 40 || c.ty == 41 { return Some(NodeType::Composite); }
                out_kind.get(&c.ty).copied()
            };
            for c in m.components.iter().chain(m.bridges.iter()) {
                for i in c.inputs() {
                    if let Some(k) = kind_of(i.component_id, i.node_index) {
                        *ins.entry((c.ty, i.slot.to_string())).or_default().entry(format!("{:?}", k)).or_default() += 1;
                        // consumer side tells us the source's output kind
                        if let Some(src) = m.component(i.component_id) {
                            if !m.bridges.iter().any(|b| b.id() == src.id()) {
                                let _ = src;
                            }
                        }
                    }
                }
            }
            // outputs: infer from known consumers (bridges out: 1 bool, 3 number, 5 composite; inputs of gates 1/2 bool)
            for c in m.components.iter().chain(m.bridges.iter()) {
                let consumer_kind = match (m.bridges.iter().any(|b| b.id() == c.id()), c.ty) {
                    (true, 1) => Some(NodeType::Bool), (true, 3) => Some(NodeType::Number), (true, 5) => Some(NodeType::Composite),
                    (false, 1) | (false, 2) => Some(NodeType::Bool),
                    (false, 11) | (false, 45) => Some(NodeType::Number),
                    _ => None };
                if let Some(k) = consumer_kind {
                    for i in c.inputs() {
                        if let Some(src) = m.component(i.component_id) {
                            if !m.bridges.iter().any(|b| b.id() == src.id()) {
                                *outs.entry(src.ty * 10 + i.node_index).or_default().entry(format!("{:?}", k)).or_default() += 1;
                            }
                        }
                    }
                }
            }
        }
        if _round == 3 {
            println!("INPUT SLOTS (type slot: source kinds)");
            for ((t, s), k) in &ins { println!("  {t:3} {s:5} {k:?}"); }
            println!("OUTPUTS (type*10+node: consumer kinds)");
            for (t, k) in &outs { println!("  {:3}.{} {k:?}", t / 10, t % 10); }
        }
        for (t, k) in &outs {
            if t % 10 == 0 {
                let best = k.iter().max_by_key(|x| x.1).unwrap().0;
                let nt = if best == "Bool" { NodeType::Bool } else if best == "Number" { NodeType::Number } else { NodeType::Composite };
                out_kind.entry(t / 10).or_insert(nt);
            }
        }
    }
}
