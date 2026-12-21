//! Language behaviour and error messages.
use std::path::Path;
use swb_catalog::Catalog;

fn cat() -> Option<Catalog> {
    Catalog::load(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/catalog.json")).ok()
}

fn compile(src: &str) -> Result<swbl::Output, String> {
    let cat = cat().expect("catalog");
    swbl::compile_str("test.swbl", src, Path::new("."), &cat).map_err(|e| e.to_string())
}

fn err(src: &str) -> String {
    match compile(src) {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

macro_rules! need_catalog {
    () => {
        if cat().is_none() {
            eprintln!("no catalog; skipped");
            return;
        }
    };
}

#[test]
fn example_quad_builds_and_wires_resolve() {
    need_catalog!();
    let cat = cat().unwrap();
    let ex = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quad.swbl");
    let out = swbl::compile_file(&ex, &cat).map_err(|e| e.to_string()).unwrap();
    let v = &out.vehicles[0].1;
    let (ok, bad) = v.resolve_links(&cat);
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(ok.len(), 11);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>());
}

#[test]
fn fill_loops_and_vectors() {
    need_catalog!();
    let o = compile(
        r#"vehicle "t" {
            fill block from (0,0,0) to (3,0,1)
            for (i, d) in [(1, +x), (2, -x)] { block at d * (5 + i) }
            let h = 4
            block at (0, h, 0)
        }"#,
    )
    .unwrap();
    assert_eq!(o.vehicles[0].1.component_count(), 8 + 2 + 1);
}

#[test]
fn overlap_is_an_error_with_both_places() {
    need_catalog!();
    let e = err(r#"vehicle "t" { block at (0,0,0)
        battery_large at (0,1,0) }"#);
    assert!(e.contains("overlaps") && e.contains("line 1"), "{e}");
}

#[test]
fn unknown_part_suggests() {
    need_catalog!();
    let e = err(r#"vehicle "t" { motor_mediu at (0,0,0) }"#);
    assert!(e.contains("unknown part") && e.contains("motor_medium"), "{e}");
}

#[test]
fn unknown_node_lists_nodes() {
    need_catalog!();
    let e = err(r#"vehicle "t" { a = altimeter at (0,0,0)
        b = gate_float_invert at (2,0,0)
        wire a.height -> b.number_to_invert }"#);
    assert!(e.contains("no node `height`") && e.contains("altitude (out number)"), "{e}");
}

#[test]
fn wire_type_and_direction_checks() {
    need_catalog!();
    let e = err(r#"vehicle "t" { a = altimeter at (0,0,0)
        b = battery_small at (3,0,0)
        wire a.altitude -> b.electric }"#);
    assert!(e.contains("cannot wire number"), "{e}");
    let e = err(r#"vehicle "t" { a = altimeter at (0,0,0)
        b = altimeter at (2,0,0)
        wire a.altitude -> b.altitude }"#);
    assert!(e.contains("both ends are outputs"), "{e}");
}

#[test]
fn power_nodes_must_touch() {
    need_catalog!();
    // Touching (as in examples/quad.swbl): no link, no warning.
    let o = compile(
        r#"vehicle "t" {
            f = fan_large at (18, 1, 0) facing -x
            m = motor_medium at (13, 1, 0) up -x facing +y
            wire m.rps -> f.rps }"#,
    )
    .unwrap();
    assert!(o.vehicles[0].1.links.is_empty() && o.warnings.is_empty());
    // Apart: warned, and written as a link.
    let o = compile(
        r#"vehicle "t" {
            f = fan_large at (18, 1, 0) facing -x
            m = motor_medium at (10, 1, 0) up -x facing +y
            wire m.rps -> f.rps }"#,
    )
    .unwrap();
    assert_eq!(o.vehicles[0].1.links.len(), 1);
    assert!(o.warnings[0].to_string().contains("neither touch nor share a pipe network"), "{}", o.warnings[0]);
    // Apart, joined by a run of pipes (the motor's node is at x=11, the fan's at x=15): no warning.
    let o = compile(
        r#"vehicle "t" {
            f = fan_large at (18, 1, 0) facing -x
            m = motor_medium at (10, 1, 0) up -x facing +y
            for x in 12..14 { trans_straight at (x, 1, 0) }
            wire m.rps -> f.rps }"#,
    )
    .unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    // A pipe turned the wrong way breaks the run.
    let o = compile(
        r#"vehicle "t" {
            f = fan_large at (18, 1, 0) facing -x
            m = motor_medium at (10, 1, 0) up -x facing +y
            trans_straight at (12, 1, 0)
            trans_straight at (13, 1, 0) facing +x
            trans_straight at (14, 1, 0)
            wire m.rps -> f.rps }"#,
    )
    .unwrap();
    assert!(o.warnings[0].to_string().contains("pipe network"));
}

#[test]
fn multibody_on_child_and_body() {
    need_catalog!();
    let o = compile(
        r#"vehicle "t" {
            p = multibody_pivot_a at (0, 0, 0)
            q = multibody_pivot_a at (4, 0, 0)
            on p, q {
                child of q paint #FF0000
                fill block from (0, 3, 0) to (4, 3, 0)
            }
            body { block at (10, 0, 0) }
        }"#,
    )
    .unwrap();
    let v = &o.vehicles[0].1;
    // main (2 pivots), shared child body (2 child halves + 5 blocks), separate body (1 block)
    let mut sizes: Vec<usize> = v.bodies.iter().map(|b| b.components.len()).collect();
    sizes.sort();
    assert_eq!(sizes, vec![1, 2, 7]);
    let painted = v.components().filter(|(_, c)| c.prop("bc") == Some("FF0000")).count();
    assert_eq!(painted, 1);
}

#[test]
fn properties_go_where_the_game_keeps_them() {
    need_catalog!();
    let o = compile(
        r#"vehicle "t" { button_throttle_lever at (0,0,0) {
            custom_name = "Throttle"
            max_lever_value = 300
        } }"#,
    )
    .unwrap();
    let xml = o.vehicles[0].1.to_xml();
    assert!(xml.contains(r#"custom_name="Throttle""#), "{xml}");
    assert!(xml.contains(r#"<max_lever_value text="300" value="300"/>"#), "{xml}");
}

#[test]
fn microcontroller_ports_and_expressions() {
    need_catalog!();
    let o = compile(
        r#"microcontroller "m" (2 x 1) {
            in number a at (0, 0)
            out number b at (1, 0)
            b = clamp(a * 2, -1, 1)
        }"#,
    )
    .unwrap();
    let m = &o.microcontrollers[0].1;
    assert_eq!(m.nodes.len(), 2);
    let f = m.components.iter().find(|c| c.ty == swbl::mcc::T_FUNC1).expect("function block");
    assert_eq!(f.attr("e").unwrap(), "clamp((x*2),(-1),1)");
    let e = err(r#"microcontroller "m" (2 x 1) { out number b at (0, 0) }"#);
    assert!(e.contains("never assigned"), "{e}");
}

#[test]
fn chips_are_at_most_6_by_6() {
    need_catalog!();
    assert!(err(r#"microcontroller "m" (7 x 4) { in number a at (6, 0) }"#).contains("1..6 x 1..6"));
    let o = compile(r#"microcontroller "m" (6 x 6) { in number a at (5, 5) }"#).unwrap();
    // Standalone files are written the way the game saves them.
    let xml = o.microcontrollers[0].1.to_xml();
    assert!(xml.contains("<microprocessor ") && xml.contains("<component_bridge_states>"), "{xml}");
    let back = swb_vehicle::Microcontroller::parse(&xml).unwrap();
    assert_eq!(back.nodes.len(), 1);
}

#[test]
fn deprecated_parts_warn_once() {
    need_catalog!();
    let o = compile(r#"vehicle "t" { torque_gearbox_2 at (0, 0, 0)  torque_gearbox_2 at (3, 0, 0)  block at (6, 0, 0) }"#).unwrap();
    let w: Vec<String> = o.warnings.iter().map(|w| w.to_string()).filter(|w| w.contains("deprecated")).collect();
    assert_eq!(w.len(), 1, "{w:?}");
}

#[test]
fn wheels_take_power_on_their_axle_ends() {
    need_catalog!();
    // As in preset_tractor: two wheels in the default orientation (the right one mirrored) with a
    // pipe between them on their axle (x).
    let o = compile(r#"vehicle "t" { wheel_advanced_5 at (-1, 0, 0)  trans_straight at (0, 0, 0)  wheel_advanced_5 at (1, 0, 0) { c_t = 2 } }"#).unwrap();
    let cat = cat().unwrap();
    let n = swbl::pipes::networks(&o.vehicles[0].1, &cat);
    let wheels: Vec<usize> = (0..n.ends.len()).filter(|&i| n.ends[i].node.is_some() && n.ends[i].dir[0] != 0 && n.ends[i].voxel[0] * n.ends[i].dir[0] < 0).collect();
    assert_eq!(wheels.len(), 2, "inner axle ends");
    assert!(n.joined(wheels[0], wheels[1]));
}

#[test]
fn loft_builds_a_solid_from_sections() {
    need_catalog!();
    let out = compile(r#"vehicle "v" { loft along z { at 0 ellipse(1, 1)  at 10 ellipse(6, 6) } }"#).unwrap();
    let v = &out.vehicles[0].1;
    let cells: Vec<[i32; 3]> = v.components().map(|(_, c)| c.vp).collect();
    assert!(cells.iter().all(|c| (0..=10).contains(&c[2])), "only between the first and last section");
    let width = |z: i32| cells.iter().filter(|c| c[2] == z && c[1] == 0).map(|c| c[0]).max().unwrap();
    assert!(width(0) <= 1 && width(10) >= 6 && width(0) < width(5) && width(5) < width(10));
    // Symmetric about the axis.
    assert!(cells.iter().all(|c| cells.contains(&[-c[0], c[1], c[2]])));
}

#[test]
fn loft_hollow_and_skip() {
    need_catalog!();
    let solid = compile(r#"vehicle "v" { loft along z { at 0 ellipse(4, 4)  at 8 ellipse(4, 4) } }"#).unwrap().vehicles[0].1.components().count();
    let shell = compile(r#"vehicle "v" { loft along z hollow 1 { at 0 ellipse(4, 4)  at 8 ellipse(4, 4) } }"#).unwrap().vehicles[0].1.components().count();
    assert!(shell < solid / 2, "a shell is hollow: {shell} of {solid}");
    let cut = compile(r#"vehicle "v" { loft along z hollow 1 { at 0 ellipse(4, 4)  at 8 ellipse(4, 4)  skip from (3, -1, 2) to (6, 1, 4) } }"#)
        .unwrap()
        .vehicles[0]
        .1
        .components()
        .count();
    assert!(cut < shell, "the window is cut out");
}

#[test]
fn loft_along_other_axes_and_errors() {
    need_catalog!();
    let x = compile(r#"vehicle "v" { loft along x { at 0 ellipse(2, 2)  at 6 ellipse(2, 2) } }"#).unwrap();
    assert!(x.vehicles[0].1.components().all(|(_, c)| (0..=6).contains(&c.vp[0])));
    let y = compile(r#"vehicle "v" { loft along y { at 0 rect(2, 3)  at 6 rect(2, 3) } }"#).unwrap();
    assert!(y.vehicles[0].1.components().all(|(_, c)| (0..=6).contains(&c.vp[1])));
    assert!(err(r#"vehicle "v" { loft along z { at 0 blob(1, 1)  at 5 ellipse(1, 1) } }"#).contains("unknown shape"));
    assert!(err(r#"vehicle "v" { loft along z { at 0 ellipse(1, 1) } }"#).contains("at least two sections"));
    assert!(err(r#"vehicle "v" { loft along w { at 0 ellipse(1, 1)  at 3 ellipse(1, 1) } }"#).contains("x, y or z"));
    assert!(err(r#"vehicle "v" { loft along z part fan_large { at 0 ellipse(1, 1)  at 3 ellipse(1, 1) } }"#).contains("1-voxel part"));
}

#[test]
fn editor_graph_roundtrip() {
    need_catalog!();
    let source = r#"graph "Phase timer" (2 x 1) {
        description "Cycle test"
        attr "id_counter" = "14"
        in bool 1 "Start" at (0, 0) bridge 10 "Start input"
        out number 2 "Phase" at (1, 0) bridge 11 ""
        bridge 10 type 0 { field "out1" {} }
        bridge 11 type 3 { pin "in1" from 12 }
        block 12 type 37 {
            pin "in1" from 10
            pin "in2" from 13 output 1
            field "inc" { attr "value" = "0.015" }
        }
        block 13 type 56 {
            attr "script" = "function onTick()\n-- \"quote\" & test\nend"
            pin "in1" from 12
            field "out1" {} field "out2" {}
        }
    }"#;
    let mc = compile(source).unwrap().microcontrollers.remove(0).1;
    let saved = swb_vehicle::Microcontroller::parse(&mc.to_xml()).unwrap();
    let graph = swbl::syntax::graph::source(&saved);
    let restored = compile(&graph).unwrap().microcontrollers.remove(0).1;
    assert_eq!(mc.to_xml(), restored.to_xml());
    assert_eq!(restored.components[0].input("in2").unwrap().node_index, 1);
    let mut files = swbl::MemFiles::default();
    files.0.insert("chip.swmc".into(), graph);
    files.0.insert("bot.swbl".into(), r#"import "chip.swmc" as timer
        vehicle "Bot" { brain = microcontroller timer at (0,0,0) }"#.into());
    let out = swbl::compile_with(&files, "bot.swbl", &cat().unwrap()).unwrap();
    assert_eq!(out.vehicles[0].1.components().next().unwrap().1.microcontroller.as_ref().unwrap().to_xml(), mc.to_xml());
}

#[test]
fn editor_graph_diagnostics() {
    need_catalog!();
    for (body, expected) in [
        ("block 1 type 5 {} bridge 1 type 1 {}", "duplicate graph component"),
        ("block 2 type 6 { pin \"in1\" from 99 }", "unknown graph component"),
        ("in bool 1 \"Key\" at (0,0) bridge 3 \"\"", "missing bridge"),
        ("attr \"width\" = \"9\"", "reserved graph attribute"),
    ] {
        assert!(err(&format!("graph \"Test\" (1 x 1) {{ {body} }}")).contains(expected));
    }
}
