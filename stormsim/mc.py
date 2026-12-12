"""Microcontroller logic and Lua scripts.

Every logic block reads the values its inputs had on the previous tick, which
gives the one-tick-per-block delay the game has. The Lua block runs the real
script in Lua 5.3 (the version Stormworks uses) through lupa.
"""
from __future__ import annotations

import warnings
import xml.etree.ElementTree as ET

from lupa.lua53 import LuaError, LuaRuntime

N_CHANNELS = 32


class Composite:
    __slots__ = ("numbers", "bools")

    def __init__(self, numbers=None, bools=None):
        self.numbers = list(numbers) if numbers is not None else [0.0] * N_CHANNELS
        self.bools = list(bools) if bools is not None else [False] * N_CHANNELS

    def copy(self) -> "Composite":
        return Composite(self.numbers, self.bools)


EMPTY = Composite()

# Helpers available in function blocks ("x*y", "clamp(x,0,1)", ...).
_FUNC_PRELUDE = """
local m = math
abs, sin, cos, tan, asin, acos, sqrt, floor, ceil, exp, log =
  m.abs, m.sin, m.cos, m.tan, m.asin, m.acos, m.sqrt, m.floor, m.ceil, m.exp, m.log
pi = m.pi
function atan(y, x) if x == nil then return m.atan(y) end return m.atan(y, x) end
function min(a, b) return m.min(a, b) end
function max(a, b) return m.max(a, b) end
function clamp(v, lo, hi) return m.max(lo, m.min(hi, v)) end
function lerp(a, b, t) return a + (b - a) * t end
function sgn(v) if v > 0 then return 1 elseif v < 0 then return -1 end return 0 end
function pow(a, b) return a ^ b end
function fmod(a, b) return m.fmod(a, b) end
"""
_FUNC_VARS = ("x", "y", "z", "w", "a", "b", "c", "d")
_func_rt = None


def compile_function(expr: str):
    """Compile a Stormworks function-block expression into a Python callable."""
    global _func_rt
    if _func_rt is None:
        _func_rt = LuaRuntime(unpack_returned_tuples=True)
        _func_rt.execute(_FUNC_PRELUDE)
    expr = (expr or "0").replace("!=", "~=")
    src = "return function(" + ",".join(_FUNC_VARS) + ") return (" + expr + ") end"
    try:
        f = _func_rt.execute(src)
    except LuaError as e:
        warnings.warn(f"cannot compile function block '{expr}': {e}")
        return lambda *a: 0.0

    def call(*args):
        try:
            v = f(*(list(args) + [0.0] * (8 - len(args))))
            return float(v) if v is not None else 0.0
        except (LuaError, TypeError, ValueError):
            return 0.0
    return call


class LuaScript:
    """One Lua block. Outputs are cleared every tick, as in the game."""

    def __init__(self, source: str, name: str, http_handler=None, properties=None):
        self.name = name
        self.error = None
        self.inp = Composite()
        self.out = Composite()
        self.http_handler = http_handler      # callable(port, url) -> response text
        self.properties = properties or {}    # label -> value, for property.get*
        self._pending_replies = []
        self.rt = LuaRuntime(unpack_returned_tuples=True)
        g = self.rt.globals()
        api = self.rt.eval("{}")
        api["input"] = self.rt.table(
            getNumber=lambda i: self.inp.numbers[int(i) - 1] if 1 <= int(i) <= N_CHANNELS else 0.0,
            getBool=lambda i: self.inp.bools[int(i) - 1] if 1 <= int(i) <= N_CHANNELS else False,
        )
        api["output"] = self.rt.table(setNumber=self._set_number, setBool=self._set_bool)
        api["property"] = self.rt.table(
            getNumber=lambda label: float(self.properties.get(label, 0.0)),
            getBool=lambda label: bool(self.properties.get(label, False)),
            getText=lambda label: str(self.properties.get(label, "")),
        )
        api["async"] = self.rt.table(httpGet=self._http_get)
        g["sw_api"] = api
        self.env = self.rt.execute("""
            local api = sw_api; sw_api = nil
            local function stub() return setmetatable({}, {__index = function() return function() return 0 end end}) end
            local env = {
              input = api.input, output = api.output, property = api.property, async = api.async,
              screen = stub(), map = stub(),
              math = math, string = string, table = table,
              pairs = pairs, ipairs = ipairs, next = next, select = select, type = type,
              tostring = tostring, tonumber = tonumber, pcall = pcall, error = error, assert = assert,
              setmetatable = setmetatable, getmetatable = getmetatable,
              rawget = rawget, rawset = rawset, rawequal = rawequal, rawlen = rawlen,
            }
            env._ENV = env
            return env
        """)
        try:
            chunk = self.rt.globals().load(source, "=" + name, "t", self.env)
            if isinstance(chunk, tuple):  # load() returned (nil, message)
                raise LuaError(chunk[1])
            chunk()
        except LuaError as e:
            self.error = f"load error: {e}"
        self.on_tick = self.env["onTick"]
        self.http_reply = self.env["httpReply"]

    def _set_number(self, i, v):
        i = int(i)
        if 1 <= i <= N_CHANNELS:
            self.out.numbers[i - 1] = float(v)

    def _set_bool(self, i, v):
        i = int(i)
        if 1 <= i <= N_CHANNELS:
            self.out.bools[i - 1] = bool(v)

    def _http_get(self, port, url):
        resp = self.http_handler(int(port), str(url)) if self.http_handler else ""
        self._pending_replies.append((int(port), str(url), resp))

    def tick(self, inp: Composite) -> Composite:
        self.inp = inp
        self.out = Composite()
        if self.error:
            return self.out
        replies, self._pending_replies = self._pending_replies, []
        try:
            if self.http_reply is not None:
                for port, url, resp in replies:
                    self.http_reply(port, url, resp)
            if self.on_tick is not None:
                self.on_tick()
        except LuaError as e:
            self.error = f"runtime error: {e}"
            warnings.warn(f"Lua script {self.name} stopped: {e}")
        return self.out


# Bridge types inside a microcontroller definition.
BRIDGE_IN = {0: "bool", 2: "number", 4: "composite"}
BRIDGE_OUT = {1: "bool", 3: "number", 5: "composite"}


def _num(el, attr="value", default=0.0):
    if el is None:
        return default
    v = el.get(attr)
    return float(v) if v not in (None, "") else default


class Microcontroller:
    """Evaluates one <microprocessor_definition> tick by tick."""

    def __init__(self, mdef: ET.Element, name: str, http_handler=None, logic_delay=True):
        self.name = mdef.get("name", name)
        self.logic_delay = logic_delay
        self.blocks = {}      # id -> (type, object element)
        self.inputs = {}      # bridge id -> current value from the vehicle
        self.outputs = {}     # bridge id -> value sent to the vehicle
        self.scripts = {}     # id -> LuaScript
        self.funcs = {}       # id -> compiled function
        self.unsupported = set()
        self.properties = {}
        grp = mdef.find("group")
        for c in grp.findall("./components/c"):
            obj = c.find("object")
            self.blocks[int(obj.get("id"))] = (int(c.get("type", 0)), obj)
        self.bridges = {}
        for c in grp.findall("./components_bridge/c"):
            obj = c.find("object")
            self.bridges[int(obj.get("id"))] = (int(c.get("type", 0)), obj)
        for bid, (t, obj) in self.blocks.items():
            if t == 34:       # property number
                self.properties[obj.get("n", "")] = _num(obj.find("v"))
        for bid, (t, obj) in self.blocks.items():
            if t == 56:
                self.scripts[bid] = LuaScript(obj.get("script", ""), f"{self.name}#lua{bid}",
                                              http_handler, self.properties)
            elif t == 10:
                self.funcs[bid] = compile_function(obj.get("e", "0"))
        # Blocks nothing reads from (leftovers in the editor) are skipped, so
        # an unsupported but unused block does not trigger a warning.
        referenced = {int(el.get("component_id"))
                      for _, obj in list(self.blocks.values()) + list(self.bridges.values())
                      for el in obj if el.get("component_id") is not None}
        self.blocks = {bid: v for bid, v in self.blocks.items()
                       if bid in referenced or v[0] == 56}
        self.prev = {}        # block/bridge id -> output value from last tick

    # ---- helpers -------------------------------------------------------
    def _src(self, obj, tag):
        el = obj.find(tag)
        if el is None or el.get("component_id") is None:
            return None
        return int(el.get("component_id"))

    def _val(self, src, kind):
        if src is None:
            return {"number": 0.0, "bool": False, "composite": EMPTY}[kind]
        v = self.prev.get(src)
        if v is None:
            return {"number": 0.0, "bool": False, "composite": EMPTY}[kind]
        if kind == "number":
            return float(v) if not isinstance(v, Composite) else 0.0
        if kind == "bool":
            return bool(v) if not isinstance(v, Composite) else False
        return v if isinstance(v, Composite) else EMPTY

    def _eval_block(self, bid, t, obj):
        num = lambda tag: self._val(self._src(obj, tag), "number")
        if t == 15:                       # constant number
            return _num(obj.find("n"))
        if t == 34:                       # property number
            return _num(obj.find("v"))
        if t == 10:                       # function, inputs x..d on in1..in8
            args = [num(f"in{k}") for k in range(1, 9)]
            return self.funcs[bid](*args)
        if t == 11:                       # clamp
            lo, hi = _num(obj.find("min")), _num(obj.find("max"))
            return max(lo, min(hi, num("in1")))
        if t == 31:                       # composite read number, channel i (0-based)
            comp = self._val(self._src(obj, "in1"), "composite")
            return comp.numbers[int(obj.get("i", 0))]
        if t == 40:                       # composite write number
            base = self._val(self._src(obj, "inc"), "composite").copy()
            off, count = int(obj.get("offset", 0)), int(obj.get("count", 1))
            for k in range(count):
                if off + k < N_CHANNELS:
                    base.numbers[off + k] = num(f"in{k + 1}")
            return base
        if t == 56:                       # Lua script
            comp = self._val(self._src(obj, "in1"), "composite")
            return self.scripts[bid].tick(comp)
        if t not in self.unsupported:
            self.unsupported.add(t)
            warnings.warn(f"{self.name}: logic block type {t} (id {bid}) is not simulated yet; it outputs 0")
        return 0.0

    def tick(self, bridge_inputs: dict) -> dict:
        """bridge_inputs: bridge id -> value from the vehicle. Returns bridge id -> output value."""
        cur = {}
        for bid, (t, obj) in self.bridges.items():
            if t in BRIDGE_IN:
                cur[bid] = bridge_inputs.get(bid, {"number": 0.0, "bool": False, "composite": EMPTY}[BRIDGE_IN[t]])
        for bid, (t, obj) in self.blocks.items():
            cur[bid] = self._eval_block(bid, t, obj)
        out = {}
        for bid, (t, obj) in self.bridges.items():
            if t in BRIDGE_OUT:
                out[bid] = self._val(self._src(obj, "in1"), BRIDGE_OUT[t])
        self.prev = cur
        return out

    def script_errors(self):
        return {s.name: s.error for s in self.scripts.values() if s.error}
