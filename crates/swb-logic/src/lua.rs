//! Lua 5.3 scripts with the Stormworks microcontroller API.

use crate::value::Composite;
use mlua::{Function, HookTriggers, Lua, LuaOptions, StdLib, Value as LV, VmState};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Property values a script can read with `property.get*` (from the chip's property components).
#[derive(Debug, Clone, Default)]
pub struct Properties {
    pub numbers: HashMap<String, f32>,
    pub bools: HashMap<String, bool>,
    pub texts: HashMap<String, String>,
}

/// One recorded `screen.*` call from `onDraw`.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawOp {
    pub func: String,
    pub args: Vec<f64>,
    pub text: Option<String>,
}

#[derive(Default)]
struct Io {
    input: Composite,
    output: Composite,
    props: Properties,
    http: Vec<(u16, String)>,
    log: Vec<String>,
    draw: Vec<DrawOp>,
    screen: (u32, u32),
}

/// Instructions one callback may run before it is stopped (the game also stops runaway scripts).
pub const INSTRUCTION_BUDGET: u32 = 20_000_000;

pub struct Script {
    lua: Lua,
    io: Rc<RefCell<Io>>,
    budget: Rc<RefCell<u32>>,
    /// Set once the script has raised an error; the game stops running it.
    pub error: Option<String>,
}

fn f32_arg(v: Option<f64>) -> f32 {
    v.unwrap_or(0.0) as f32
}

impl Script {
    pub fn new(code: &str, props: Properties) -> Result<Script, String> {
        let lua = Lua::new_with(StdLib::MATH | StdLib::STRING | StdLib::TABLE, LuaOptions::default()).map_err(|e| e.to_string())?;
        let io = Rc::new(RefCell::new(Io { props, screen: (32, 32), ..Default::default() }));
        let budget = Rc::new(RefCell::new(INSTRUCTION_BUDGET));
        let r: mlua::Result<()> = (|| {
            let g = lua.globals();
            for name in ["dofile", "loadfile", "load", "loadstring", "require", "collectgarbage"] {
                g.set(name, LV::Nil)?;
            }

            let input = lua.create_table()?;
            let s = io.clone();
            input.set("getNumber", lua.create_function(move |_, i: i64| Ok(s.borrow().input.num(i as usize) as f64))?)?;
            let s = io.clone();
            input.set("getBool", lua.create_function(move |_, i: i64| Ok(s.borrow().input.bool(i as usize)))?)?;
            g.set("input", input)?;

            let output = lua.create_table()?;
            let s = io.clone();
            output.set("setNumber", lua.create_function(move |_, (i, v): (i64, Option<f64>)| {
                s.borrow_mut().output.set_num(i as usize, f32_arg(v));
                Ok(())
            })?)?;
            let s = io.clone();
            output.set("setBool", lua.create_function(move |_, (i, v): (i64, Option<bool>)| {
                s.borrow_mut().output.set_bool(i as usize, v.unwrap_or(false));
                Ok(())
            })?)?;
            g.set("output", output)?;

            let property = lua.create_table()?;
            let s = io.clone();
            property.set("getNumber", lua.create_function(move |_, n: String| Ok(s.borrow().props.numbers.get(&n).copied().unwrap_or(0.0) as f64))?)?;
            let s = io.clone();
            property.set("getBool", lua.create_function(move |_, n: String| Ok(s.borrow().props.bools.get(&n).copied().unwrap_or(false)))?)?;
            let s = io.clone();
            property.set("getText", lua.create_function(move |_, n: String| Ok(s.borrow().props.texts.get(&n).cloned().unwrap_or_default()))?)?;
            g.set("property", property)?;

            let asy = lua.create_table()?;
            let s = io.clone();
            asy.set("httpGet", lua.create_function(move |_, (port, req): (i64, String)| {
                s.borrow_mut().http.push((port as u16, req));
                Ok(())
            })?)?;
            g.set("async", asy)?;

            let debug = lua.create_table()?;
            let s = io.clone();
            debug.set("log", lua.create_function(move |_, msg: String| {
                s.borrow_mut().log.push(msg);
                Ok(())
            })?)?;
            g.set("debug", debug)?;
            let s = io.clone();
            g.set("print", lua.create_function(move |_, args: mlua::Variadic<LV>| {
                let parts: Vec<String> = args.iter().map(|a| a.to_string().unwrap_or_default()).collect();
                s.borrow_mut().log.push(parts.join("\t"));
                Ok(())
            })?)?;

            // screen.*: draw calls are recorded during onDraw.
            let screen = lua.create_table()?;
            let s = io.clone();
            screen.set("getWidth", lua.create_function(move |_, ()| Ok(s.borrow().screen.0))?)?;
            let s = io.clone();
            screen.set("getHeight", lua.create_function(move |_, ()| Ok(s.borrow().screen.1))?)?;
            for f in [
                "setColor", "drawClear", "drawLine", "drawCircle", "drawCircleF", "drawRect", "drawRectF", "drawTriangle", "drawTriangleF",
                "drawText", "drawTextBox", "drawMap", "setMapColorOcean", "setMapColorShallows", "setMapColorLand", "setMapColorGrass",
                "setMapColorSand", "setMapColorSnow", "setMapColorRock", "setMapColorGravel",
            ] {
                let s = io.clone();
                let name = f.to_string();
                screen.set(f, lua.create_function(move |_, args: mlua::Variadic<LV>| {
                    let mut nums = vec![];
                    let mut text = None;
                    for a in args.iter() {
                        match a {
                            LV::Integer(i) => nums.push(*i as f64),
                            LV::Number(n) => nums.push(*n),
                            LV::String(t) => text = Some(t.to_string_lossy().to_string()),
                            LV::Boolean(b) => nums.push(*b as i32 as f64),
                            _ => {}
                        }
                    }
                    s.borrow_mut().draw.push(DrawOp { func: name.clone(), args: nums, text });
                    Ok(())
                })?)?;
            }
            g.set("screen", screen)?;

            // map.*: world <-> screen conversion (zoom = km across the screen width).
            let map = lua.create_table()?;
            map.set("mapToScreen", lua.create_function(|_, (mx, my, zoom, sw, sh, wx, wy): (f64, f64, f64, f64, f64, f64, f64)| {
                let mpp = zoom * 1000.0 / sw;
                Ok((sw / 2.0 + (wx - mx) / mpp, sh / 2.0 - (wy - my) / mpp))
            })?)?;
            map.set("screenToMap", lua.create_function(|_, (mx, my, zoom, sw, sh, px, py): (f64, f64, f64, f64, f64, f64, f64)| {
                let mpp = zoom * 1000.0 / sw;
                Ok((mx + (px - sw / 2.0) * mpp, my - (py - sh / 2.0) * mpp))
            })?)?;
            g.set("map", map)?;
            Ok(())
        })();
        r.map_err(|e| e.to_string())?;

        let b = budget.clone();
        lua.set_hook(HookTriggers::new().every_nth_instruction(10_000), move |_, _| {
            let mut left = b.borrow_mut();
            if *left <= 10_000 {
                return Err(mlua::Error::runtime("script ran too long (instruction budget exceeded)"));
            }
            *left -= 10_000;
            Ok(VmState::Continue)
        });

        let script = Script { lua, io, budget, error: None };
        // Run the chunk once: it defines onTick/onDraw and may initialise globals.
        let r = script.lua.load(code).set_name("script").exec();
        script.reset_budget();
        r.map_err(|e| e.to_string())?;
        Ok(script)
    }

    fn reset_budget(&self) {
        *self.budget.borrow_mut() = INSTRUCTION_BUDGET;
    }

    fn call(&mut self, name: &str, args: impl mlua::IntoLuaMulti) -> bool {
        if self.error.is_some() {
            return false;
        }
        let f: Option<Function> = self.lua.globals().get(name).ok();
        let Some(f) = f else { return false };
        self.reset_budget();
        if let Err(e) = f.call::<()>(args) {
            self.error = Some(e.to_string());
            return false;
        }
        true
    }

    /// One logic tick: `onTick()` with this input composite; returns the output composite.
    pub fn tick(&mut self, input: Composite) -> Composite {
        self.io.borrow_mut().input = input;
        self.call("onTick", ());
        self.io.borrow().output
    }

    /// One frame: `onDraw()` on a w x h screen; returns the draw calls.
    pub fn draw(&mut self, w: u32, h: u32) -> Vec<DrawOp> {
        {
            let mut io = self.io.borrow_mut();
            io.screen = (w, h);
            io.draw.clear();
        }
        self.call("onDraw", ());
        std::mem::take(&mut self.io.borrow_mut().draw)
    }

    /// Requests made with `async.httpGet` since the last call.
    pub fn take_http_requests(&mut self) -> Vec<(u16, String)> {
        std::mem::take(&mut self.io.borrow_mut().http)
    }

    /// Delivers a reply: calls `httpReply(port, request, body)`.
    pub fn http_reply(&mut self, port: u16, request: &str, body: &str) {
        self.call("httpReply", (port as i64, request.to_string(), body.to_string()));
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.io.borrow_mut().log)
    }

    pub fn set_properties(&mut self, props: Properties) {
        self.io.borrow_mut().props = props;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_and_properties() {
        let mut props = Properties::default();
        props.numbers.insert("gain".into(), 2.0);
        let mut s = Script::new(
            "t = 0\nfunction onTick() t = t + 1; output.setNumber(1, input.getNumber(3) * property.getNumber('gain')); output.setBool(2, t > 1) end",
            props,
        )
        .unwrap();
        let mut c = Composite::default();
        c.set_num(3, 1.5);
        let o = s.tick(c);
        assert_eq!(o.num(1), 3.0);
        assert!(!o.bool(2));
        assert!(s.tick(c).bool(2));
    }

    #[test]
    fn sandbox_and_errors() {
        assert!(Script::new("os.exit()", Properties::default()).is_err());
        let mut s = Script::new("function onTick() error('boom') end", Properties::default()).unwrap();
        s.tick(Composite::default());
        assert!(s.error.as_deref().unwrap().contains("boom"));
        let mut s = Script::new("function onTick() while true do end end", Properties::default()).unwrap();
        s.tick(Composite::default());
        assert!(s.error.as_deref().unwrap().contains("too long"));
    }

    #[test]
    fn http_and_draw() {
        let mut s = Script::new(
            "function onTick() async.httpGet(8765, '/log?d=1') end\nfunction httpReply(p, r, b) debug.log(b) end\nfunction onDraw() screen.setColor(255,0,0) screen.drawText(1,2,'hi') end",
            Properties::default(),
        )
        .unwrap();
        s.tick(Composite::default());
        assert_eq!(s.take_http_requests(), vec![(8765, "/log?d=1".to_string())]);
        s.http_reply(8765, "/log?d=1", "ok");
        assert_eq!(s.take_log(), vec!["ok".to_string()]);
        let d = s.draw(96, 64);
        assert_eq!(d[1].text.as_deref(), Some("hi"));
    }
}

/// Compiles without running. Err: (line, message) of the first syntax error.
pub fn check_syntax(code: &str) -> Result<(), (usize, String)> {
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| (1, e.to_string()))?;
    match lua.load(code).set_name("=script").into_function() {
        Ok(_) => Ok(()),
        Err(e) => {
            let msg = match &e {
                mlua::Error::SyntaxError { message, .. } => message.clone(),
                e => e.to_string(),
            };
            // "script:12: message"
            let mut it = msg.splitn(3, ':');
            let (_, line, rest) = (it.next(), it.next(), it.next());
            match (line.and_then(|l| l.trim().parse().ok()), rest) {
                (Some(l), Some(r)) => Err((l, r.trim().to_string())),
                _ => Err((1, msg)),
            }
        }
    }
}

#[cfg(test)]
mod syntax_tests {
    #[test]
    fn reports_line() {
        assert!(super::check_syntax("function onTick() end").is_ok());
        let (line, msg) = super::check_syntax("x = 1\nfunction onTick(\nend").unwrap_err();
        assert_eq!(line, 3, "{msg}");
    }
}
