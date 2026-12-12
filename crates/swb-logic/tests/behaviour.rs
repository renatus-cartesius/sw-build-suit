//! Chips written in SWBL, compiled, and run.
use std::path::Path;
use swb_catalog::Catalog;
use swb_logic::{Composite, McRuntime, Value};

fn chip(src: &str) -> McRuntime {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cat = Catalog::load(root.join("catalog/catalog.json")).unwrap_or_default();
    let out = swbl::compile_str("t.swmc", src, &root.join("examples"), &cat).map_err(|e| e.to_string()).unwrap();
    let (rt, w) = McRuntime::new(&out.microcontrollers[0].1);
    assert!(w.is_empty(), "{:?}", w);
    rt
}

#[test]
fn expression_gate_and_delay() {
    let mut rt = chip(
        r#"microcontroller "t" (2 x 1) {
            in number a at (0, 0)
            out number b at (1, 0)
            b = clamp(a * 2, -1, 1)
        }"#,
    );
    let mut seen = vec![];
    for _ in 0..4 {
        rt.tick(&[Value::Num(0.3), Value::None]);
        seen.push(rt.port(1).as_num());
    }
    // Model: every component reads last tick's values -> function (1 tick) + output bridge (1 tick).
    assert_eq!(seen, vec![0.0, 0.0, 0.6, 0.6]);
}

#[test]
fn lua_reads_packed_inputs_and_properties() {
    let mut rt = chip(
        r#"microcontroller "t" (3 x 1) {
            in composite base at (0, 0)
            in number extra at (1, 0)
            out number y at (2, 0)
            property number gain = 10
            script = lua """
                function onTick()
                    output.setNumber(1, (input.getNumber(1) + input.getNumber(5)) * property.getNumber('gain'))
                end
            """ {
                input base
                input extra -> 5
            }
            y = script.out[1]
        }"#,
    );
    let mut base = Composite::default();
    base.set_num(1, 1.0);
    for _ in 0..6 {
        rt.tick(&[Value::Comp(base), Value::Num(0.5), Value::None]);
    }
    assert_eq!(rt.port(2).as_num(), 15.0);
    assert!(rt.script_errors().is_empty());
}

#[test]
fn copter_brain_runs_real_script() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cat = Catalog::load(root.join("catalog/catalog.json")).unwrap_or_default();
    let out = swbl::compile_file(&root.join("examples/copter_brain.swmc"), &cat).map_err(|e| e.to_string()).unwrap();
    let (mut rt, w) = McRuntime::new(&out.microcontrollers[0].1);
    assert!(w.is_empty(), "{w:?}");
    // On the ground, level, target above: all four motors get the same positive throttle.
    let phys = Composite::default();
    let ports = [Value::Comp(phys), Value::Num(18.6), Value::Num(30.0), Value::None, Value::None, Value::None, Value::None];
    for _ in 0..120 {
        rt.tick(&ports);
        let _ = rt.take_http_requests();
    }
    assert!(rt.script_errors().is_empty(), "{:?}", rt.script_errors());
    let m: Vec<f32> = (3..7).map(|i| rt.port(i).as_num()).collect();
    assert!(m.iter().all(|x| *x > 0.0 && *x <= 1.0), "{m:?}");
    assert!(m.iter().all(|x| (x - m[0]).abs() < 1e-6), "{m:?}");
}

#[test]
fn stateful_gates() {
    // SR latch via a bool function and memory, blinker-free: push-to-toggle behaviour through Lua.
    let mut rt = chip(
        r#"microcontroller "t" (2 x 1) {
            in bool press at (0, 0)
            out bool state at (1, 0)
            script = lua """
                on = false; was = false
                function onTick()
                    local p = input.getBool(1)
                    if p and not was then on = not on end
                    was = p
                    output.setBool(1, on)
                end
            """
            state = script.bool[1]
        }"#,
    );
    let presses = [false, true, true, false, true, false, false, false, false, false, false];
    let mut states = vec![];
    for p in presses {
        rt.tick(&[Value::Bool(p), Value::None]);
        states.push(rt.port(1).as_bool());
    }
    // Press 1 (tick 1) and press 2 (tick 4) toggle on, then off. Each change shows 4 ticks later:
    // composite write, script, composite read, output bridge.
    let expect = [false, false, false, false, false, true, true, true, false, false, false];
    assert_eq!(states, expect);
}
