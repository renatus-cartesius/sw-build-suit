// Shows, for chosen component types, the constants and tooltip/port labels around them.
fn main() {
    let mut a = std::env::args().skip(1);
    let types: Vec<i64> = a.next().unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    let mut shown = std::collections::HashMap::<i64, usize>::new();
    for f in a {
        let Ok(v) = swb_vehicle::Vehicle::load(&f) else { continue };
        for (_, c) in v.components() {
            let Some(m) = &c.microcontroller else { continue };
            for comp in &m.components {
                if !types.contains(&comp.ty) { continue; }
                let n = shown.entry(comp.ty).or_default();
                if *n >= 6 { continue; }
                let desc = |id: i64| -> String {
                    match m.component(id) {
                        Some(s) if s.ty == 15 => format!("const {}", s.value("n").unwrap_or(0.0)),
                        Some(s) if s.ty == 34 => format!("prop {} = {}", s.attr("n").unwrap_or_default(), s.value("v").unwrap_or(0.0)),
                        Some(s) if m.bridges.iter().any(|b| b.id() == id) => format!("port {}", m.nodes.iter().find(|n| n.component_id == id).map(|n| n.label.clone()).unwrap_or_default()),
                        Some(s) => format!("t{}", s.ty),
                        None => "?".into(),
                    }
                };
                let ins: Vec<String> = comp.inputs().map(|i| format!("{}={}", i.slot, desc(i.component_id))).collect();
                let consumers: Vec<String> = m.components.iter().chain(&m.bridges).filter(|x| x.inputs().any(|i| i.component_id == comp.id())).map(|x| {
                    if m.bridges.iter().any(|b| b.id() == x.id()) { format!("port {}", m.nodes.iter().find(|n| n.component_id == x.id()).map(|n| n.label.clone()).unwrap_or_default()) }
                    else if x.ty == 43 || x.ty == 44 { format!("tooltip {}", x.attr("l").unwrap_or_default()) } else { format!("t{}", x.ty) }
                }).collect();
                println!("t{} [{}]  ins: {}  -> {}", comp.ty, m.name, ins.join(", "), consumers.join(", "));
                *n += 1;
            }
        }
    }
}
