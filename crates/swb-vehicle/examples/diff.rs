fn main() {
    let p = std::env::args().nth(1).unwrap();
    let s = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string();
    let v = swb_vehicle::Vehicle::parse(&s).unwrap();
    let v2 = swb_vehicle::Vehicle::parse(&v.to_xml()).unwrap();
    if v.root_attrs != v2.root_attrs { println!("root {:?} vs {:?}", v.root_attrs, v2.root_attrs); }
    if v.links != v2.links { println!("links differ"); }
    for (b, b2) in v.bodies.iter().zip(&v2.bodies) {
        if b.attrs != b2.attrs || b.extra != b2.extra { println!("body attrs/extra differ"); }
        for (c, c2) in b.components.iter().zip(&b2.components) {
            if c != c2 { if c.props != c2.props { for (a,b) in c.props.iter().zip(&c2.props) { if a!=b {println!("prop {:?} {:?}",a,b);} } } if c.prop_elements != c2.prop_elements { for (a,b) in c.prop_elements.iter().zip(&c2.prop_elements) { if a!=b {println!("EL {}\n   {}",a,b); break;} } } if c.logic_slots != c2.logic_slots {println!("slots");} return; }
        }
    }
}
